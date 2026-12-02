use std::{fs, path::PathBuf, sync::Arc, time::Instant};

use async_trait::async_trait;
use chrono::Utc;
use uuid::Uuid;

use crate::{
    audio::AudioClip,
    domain::{
        ActiveAppInfo, DictationMetrics, DictationRecord, DictationStatus, Mode, PipelineState,
    },
    error::EarError,
    llm::LlmRequest,
    models::ModelManager,
    platform::{PasteService, SecretStore},
    postprocess::{apply_replacements, compose_prompt, PricingCatalog, PromptContext},
    providers::{llm_provider, resolve_stt_provider},
    storage::{ConfigStore, HistoryStore},
    stt::SttRequest,
};

#[async_trait]
pub trait DictationStageSink: Send + Sync {
    async fn on_stage(&self, stage: PipelineState);
}

struct NullStageSink;

#[async_trait]
impl DictationStageSink for NullStageSink {
    async fn on_stage(&self, _stage: PipelineState) {}
}

#[derive(Debug, Clone)]
pub struct ActiveDictation {
    pub id: String,
    pub mode: Mode,
    pub active_app: Option<ActiveAppInfo>,
    pub selected_text: Option<String>,
    pub created_at: String,
}

impl ActiveDictation {
    pub fn new(
        mode: Mode,
        active_app: Option<ActiveAppInfo>,
        selected_text: Option<String>,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            mode,
            active_app,
            selected_text,
            created_at: Utc::now().to_rfc3339(),
        }
    }
}

pub struct DictationExecutor {
    data_dir: PathBuf,
    history: Arc<dyn HistoryStore>,
    config: Arc<dyn ConfigStore>,
    secrets: Arc<dyn SecretStore>,
    paste: Arc<dyn PasteService>,
    models: Option<Arc<ModelManager>>,
}

impl DictationExecutor {
    pub fn new(
        data_dir: PathBuf,
        history: Arc<dyn HistoryStore>,
        config: Arc<dyn ConfigStore>,
        secrets: Arc<dyn SecretStore>,
        paste: Arc<dyn PasteService>,
    ) -> Self {
        Self {
            data_dir,
            history,
            config,
            secrets,
            paste,
            models: None,
        }
    }

    pub fn with_models(mut self, models: Arc<ModelManager>) -> Self {
        self.models = Some(models);
        self
    }

    /// Execute one captured clip. Every return includes a record suitable for
    /// `ear://dictation-complete`; failures are data, not lost Rust errors.
    pub async fn execute(&self, dictation: ActiveDictation, audio: AudioClip) -> DictationRecord {
        self.execute_with_stage_sink(dictation, audio, &NullStageSink)
            .await
    }

    pub async fn execute_with_stage_sink(
        &self,
        dictation: ActiveDictation,
        audio: AudioClip,
        stage_sink: &dyn DictationStageSink,
    ) -> DictationRecord {
        let started = Instant::now();
        let mode = &dictation.mode;
        let mut record = DictationRecord {
            id: dictation.id.clone(),
            created_at: dictation.created_at.clone(),
            status: DictationStatus::Pending,
            mode_id: mode.id.clone(),
            mode_name: mode.name.clone(),
            stt_provider: mode.voice_model.provider_id.clone(),
            stt_model: mode.voice_model.model_id.clone(),
            llm_provider: mode
                .llm_model
                .as_ref()
                .map(|model| model.provider_id.clone()),
            llm_model: mode.llm_model.as_ref().map(|model| model.model_id.clone()),
            active_app_name: dictation
                .active_app
                .as_ref()
                .map(|app| app.app_name.clone()),
            active_app_id: dictation.active_app.as_ref().map(|app| app.app_id.clone()),
            selected_text: dictation.selected_text.clone(),
            raw_transcript: None,
            final_text: None,
            error_message: None,
            audio_path: Some(
                self.audio_path(&dictation.id)
                    .to_string_lossy()
                    .into_owned(),
            ),
            metrics: DictationMetrics {
                audio_duration_ms: audio.duration_ms,
                ..DictationMetrics::default()
            },
        };

        if let Err(error) = audio.write_wav(self.audio_path(&dictation.id)) {
            record.audio_path = None;
            record.status = DictationStatus::Failed;
            record.error_message = Some(error.to_string());
            let _ = self.history.insert(&record);
            return record;
        }
        if let Err(error) = self.history.insert(&record) {
            record.status = DictationStatus::Failed;
            record.error_message = Some(error.to_string());
            return record;
        }

        let vocabulary = match self.config.load_vocabulary() {
            Ok(vocabulary) => vocabulary,
            Err(error) => return self.fail(record, error, started),
        };
        let providers = match self.config.list_providers() {
            Ok(providers) => providers,
            Err(error) => return self.fail(record, error, started),
        };
        let stt = match resolve_stt_provider(
            &dictation.mode.voice_model,
            &providers,
            self.secrets.as_ref(),
            self.models.clone(),
        ) {
            Ok(provider) => provider,
            Err(error) => return self.fail(record, error, started),
        };
        let stt_response = match stt
            .transcribe(SttRequest {
                audio: audio.clone(),
                model_id: dictation.mode.voice_model.model_id.clone(),
                language: dictation.mode.voice_model.language.clone(),
                translate_to_english: dictation.mode.voice_model.translate_to_english,
                vocabulary_hints: vocabulary.iter().map(|entry| entry.term.clone()).collect(),
            })
            .await
        {
            Ok(response) => response,
            Err(error) => return self.fail(record, error, started),
        };
        record.raw_transcript = Some(stt_response.text.clone());
        record.metrics.stt_latency_ms = stt_response.latency_ms;
        if let Err(error) = self.history.update(&record) {
            return self.fail(record, error, started);
        }

        stage_sink.on_stage(PipelineState::PostProcessing).await;

        let mut final_text = stt_response.text;
        if let Some(llm_model) = &dictation.mode.llm_model {
            let llm_config = match providers
                .iter()
                .find(|provider| provider.id == llm_model.provider_id)
            {
                Some(config) => config,
                None => {
                    return self.fail(
                        record,
                        EarError::Config(format!(
                            "LLM provider '{}' is not configured",
                            llm_model.provider_id
                        )),
                        started,
                    )
                }
            };
            let llm = match llm_provider(llm_config, self.secrets.as_ref()) {
                Ok(provider) => provider,
                Err(error) => return self.fail(record, error, started),
            };
            let prompt = compose_prompt(
                &dictation.mode,
                record.raw_transcript.as_deref().unwrap_or_default(),
                &vocabulary,
                &PromptContext {
                    active_app_name: dictation
                        .active_app
                        .as_ref()
                        .map(|app| app.app_name.clone()),
                    active_window_title: dictation
                        .active_app
                        .as_ref()
                        .and_then(|app| app.window_title.clone()),
                    selected_text: dictation.selected_text.clone(),
                },
            );
            let llm_response = match llm
                .complete(LlmRequest {
                    model_id: llm_model.model_id.clone(),
                    system_prompt: prompt.system_prompt,
                    user_prompt: prompt.user_prompt,
                    max_tokens: None,
                })
                .await
            {
                Ok(response) => response,
                Err(error) => return self.fail(record, error, started),
            };
            final_text = llm_response.text;
            record.metrics.llm_latency_ms = llm_response.latency_ms;
            record.metrics.input_tokens = llm_response.usage.input_tokens;
            record.metrics.output_tokens = llm_response.usage.output_tokens;
        }

        let replacements = match self.config.load_replacements() {
            Ok(replacements) => replacements,
            Err(error) => return self.fail(record, error, started),
        };
        final_text = match apply_replacements(&final_text, &replacements) {
            Ok(text) => text.trim().to_string(),
            Err(error) => return self.fail(record, error, started),
        };
        if final_text.is_empty() {
            return self.fail(
                record,
                EarError::Stt("no transcript text was produced".to_string()),
                started,
            );
        }
        record.final_text = Some(final_text.clone());
        if let Ok(pricing) = self.config.load_pricing().map(PricingCatalog::from_value) {
            record.metrics.estimated_cost_usd = pricing.total_cost_usd(
                &dictation.mode.voice_model.model_id,
                audio.duration_ms,
                dictation.mode.llm_model.as_ref().map(|model| {
                    (
                        model.provider_id.as_str(),
                        model.model_id.as_str(),
                        record.metrics.input_tokens,
                        record.metrics.output_tokens,
                    )
                }),
            );
        }
        if let Err(error) = self.history.update(&record) {
            return self.fail(record, error, started);
        }

        let settings = match self.config.load_settings() {
            Ok(settings) => settings,
            Err(error) => return self.fail(record, error, started),
        };
        stage_sink.on_stage(PipelineState::Delivering).await;
        if let Err(error) = self
            .paste
            .paste_text(&final_text, settings.clipboard_restore_delay_ms)
        {
            return self.fail(record, error, started);
        }
        record.status = DictationStatus::Completed;
        record.metrics.total_latency_ms = started.elapsed().as_millis() as u64;
        if let Err(error) = self.history.update(&record) {
            return self.fail(record, error, started);
        }
        self.finish_audio_retention(record, &settings)
    }

    fn fail(
        &self,
        mut record: DictationRecord,
        error: EarError,
        started: Instant,
    ) -> DictationRecord {
        record.status = DictationStatus::Failed;
        record.error_message = Some(error.to_string());
        record.metrics.total_latency_ms = started.elapsed().as_millis() as u64;
        if let Err(update_error) = self.history.update(&record) {
            record.error_message = Some(format!(
                "{}; failed to update history: {update_error}",
                record.error_message.as_deref().unwrap_or_default()
            ));
        }
        if let Ok(settings) = self.config.load_settings() {
            return self.finish_audio_retention(record, &settings);
        }
        record
    }

    fn finish_audio_retention(
        &self,
        mut record: DictationRecord,
        settings: &crate::domain::AppSettings,
    ) -> DictationRecord {
        if settings.retention.save_audio_files {
            return record;
        }
        let Some(path) = record.audio_path.clone() else {
            return record;
        };
        match fs::remove_file(&path) {
            Ok(()) => record.audio_path = None,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                record.audio_path = None;
            }
            Err(error) => {
                record.status = DictationStatus::Failed;
                record.error_message = Some(format!("failed to remove temporary WAV: {error}"));
            }
        }
        if record.audio_path.is_none() {
            let _ = self.history.update(&record);
        }
        record
    }

    fn audio_path(&self, id: &str) -> PathBuf {
        self.data_dir.join("audio").join(format!("{id}.wav"))
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Mutex};

    use super::*;
    use crate::{
        domain::{
            DictationStatus, LlmModelRef, LlmProviderKind, ProviderCapability, ProviderConfig,
            ProviderKind, ReplacementRule, SttProviderKind,
        },
        error::EarResult,
        platform::SecretStore,
        storage::{seeds::starter_modes, JsonConfigStore, SqliteHistoryStore},
        test_support::{MockHttpServer, MockResponse},
    };

    #[derive(Default)]
    struct MockSecrets(Mutex<HashMap<String, String>>);

    impl SecretStore for MockSecrets {
        fn set_secret(&self, key: &str, value: &str) -> EarResult<()> {
            self.0
                .lock()
                .expect("secrets")
                .insert(key.to_string(), value.to_string());
            Ok(())
        }
        fn get_secret(&self, key: &str) -> EarResult<Option<String>> {
            Ok(self.0.lock().expect("secrets").get(key).cloned())
        }
        fn delete_secret(&self, key: &str) -> EarResult<()> {
            self.0.lock().expect("secrets").remove(key);
            Ok(())
        }
        fn has_secret(&self, key: &str) -> EarResult<bool> {
            Ok(self.0.lock().expect("secrets").contains_key(key))
        }
    }

    #[derive(Default)]
    struct MockPaste {
        values: Mutex<Vec<String>>,
        fail: bool,
    }

    impl PasteService for MockPaste {
        fn paste_text(&self, text: &str, _restore_delay_ms: u64) -> EarResult<()> {
            if self.fail {
                return Err(EarError::Platform("paste rejected".to_string()));
            }
            self.values
                .lock()
                .expect("paste values")
                .push(text.to_string());
            Ok(())
        }
    }

    fn provider(server: &MockHttpServer) -> ProviderConfig {
        ProviderConfig {
            id: "openai".to_string(),
            display_name: "OpenAI".to_string(),
            kind: ProviderKind::Openai,
            capabilities: vec![ProviderCapability::Stt, ProviderCapability::Llm],
            base_url: Some(format!("{}/v1", server.url())),
            default_model: Some("gpt-4.1-mini".to_string()),
            requires_api_key: true,
            has_api_key: true,
        }
    }

    fn mode(server: &MockHttpServer, with_llm: bool) -> Mode {
        let _ = server;
        let mut mode = starter_modes()
            .into_iter()
            .find(|mode| mode.id == "super")
            .expect("super mode");
        mode.voice_model.provider_id = "openai".to_string();
        mode.voice_model.provider_kind = SttProviderKind::Openai;
        mode.voice_model.model_id = "gpt-4o-mini-transcribe".to_string();
        mode.llm_model = with_llm.then(|| LlmModelRef {
            provider_id: "openai".to_string(),
            provider_kind: LlmProviderKind::Openai,
            model_id: "gpt-4.1-mini".to_string(),
        });
        mode
    }

    fn dictation(server: &MockHttpServer, with_llm: bool) -> ActiveDictation {
        ActiveDictation::new(
            mode(server, with_llm),
            Some(ActiveAppInfo {
                app_id: "code".to_string(),
                app_name: "Code".to_string(),
                window_title: Some("main.rs".to_string()),
            }),
            Some("selected content".to_string()),
        )
    }

    fn secrets() -> MockSecrets {
        let secrets = MockSecrets::default();
        secrets.set_secret("openai", "test-key").expect("secret");
        secrets
    }

    fn executor(
        directory: &tempfile::TempDir,
        server: &MockHttpServer,
        paste: Arc<MockPaste>,
    ) -> DictationExecutor {
        let config = JsonConfigStore::new(directory.path()).expect("config");
        config.save_provider(&provider(server)).expect("provider");
        config
            .save_vocabulary(&[
                crate::domain::VocabularyEntry {
                    id: "ear".to_string(),
                    term: "Ear".to_string(),
                    note: None,
                },
                crate::domain::VocabularyEntry {
                    id: "openai".to_string(),
                    term: "OpenAI".to_string(),
                    note: None,
                },
            ])
            .expect("vocabulary");
        config
            .save_replacements(&[ReplacementRule {
                id: "replace-ear".to_string(),
                pattern: "Ear".to_string(),
                replacement: "World".to_string(),
                is_regex: false,
                case_sensitive: true,
                whole_word: true,
                enabled: true,
            }])
            .expect("replacement");
        DictationExecutor::new(
            directory.path().to_path_buf(),
            Arc::new(
                SqliteHistoryStore::open(directory.path().join("history.sqlite")).expect("history"),
            ),
            Arc::new(config),
            Arc::new(secrets()),
            paste,
        )
    }

    #[derive(Default)]
    struct MockStages(Mutex<Vec<PipelineState>>);

    #[async_trait]
    impl DictationStageSink for MockStages {
        async fn on_stage(&self, stage: PipelineState) {
            self.0.lock().expect("stages").push(stage);
        }
    }

    #[tokio::test]
    async fn full_loop_persists_pending_raw_final_and_completed_checkpoints() {
        let server = MockHttpServer::start(vec![
            MockResponse::json(200, r#"{"text":"raw Ear"}"#),
            MockResponse::json(
                200,
                r#"{"choices":[{"message":{"content":"clean Ear"}}],"usage":{"prompt_tokens":10,"completion_tokens":4}}"#,
            ),
        ]);
        let directory = tempfile::tempdir().expect("tempdir");
        let paste = Arc::new(MockPaste::default());
        let executor = executor(&directory, &server, paste.clone());
        let stages = MockStages::default();
        let record = executor
            .execute_with_stage_sink(
                dictation(&server, true),
                AudioClip::new(vec![0.1; 1_600]),
                &stages,
            )
            .await;
        assert_eq!(
            stages.0.lock().expect("stages").as_slice(),
            &[PipelineState::PostProcessing, PipelineState::Delivering]
        );

        assert_eq!(
            record.status,
            DictationStatus::Completed,
            "dictation failed with: {:?}",
            record.error_message
        );
        assert_eq!(record.raw_transcript.as_deref(), Some("raw Ear"));
        assert_eq!(record.final_text.as_deref(), Some("clean World"));
        assert_eq!(record.metrics.audio_duration_ms, 100);
        assert_eq!(record.metrics.input_tokens, Some(10));
        assert_eq!(record.metrics.output_tokens, Some(4));
        let cost = record.metrics.estimated_cost_usd.expect("estimated cost");
        assert!((cost - 0.0000154).abs() < 1e-9);
        assert_eq!(
            paste.values.lock().expect("paste values").as_slice(),
            &["clean World"]
        );
        let audio_path = record.audio_path.expect("saved audio");
        assert!(std::path::Path::new(&audio_path).exists());
        assert!(hound::WavReader::open(audio_path).is_ok());

        let requests = server.requests();
        assert_eq!(requests.len(), 2);
        assert!(requests[0].body_text().contains("Ear OpenAI"));
        assert!(requests[1].body_text().contains("selected content"));
        let history =
            SqliteHistoryStore::open(directory.path().join("history.sqlite")).expect("history");
        assert_eq!(
            history
                .get_by_id(&record.id)
                .expect("get")
                .expect("record")
                .status,
            DictationStatus::Completed
        );
    }

    #[tokio::test]
    async fn stt_failure_preserves_pending_audio_without_pasting() {
        let server = MockHttpServer::start(vec![MockResponse::json(500, r#"{"error":"failure"}"#)]);
        let directory = tempfile::tempdir().expect("tempdir");
        let paste = Arc::new(MockPaste::default());
        let executor = executor(&directory, &server, paste.clone());
        let record = executor
            .execute(dictation(&server, true), AudioClip::new(vec![0.1; 1_600]))
            .await;
        assert_eq!(record.status, DictationStatus::Failed);
        assert!(record.error_message.expect("error").contains("500"));
        assert!(std::path::Path::new(&record.audio_path.expect("audio")).exists());
        assert!(paste.values.lock().expect("paste values").is_empty());
    }

    #[tokio::test]
    async fn llm_failure_preserves_raw_transcript() {
        let server = MockHttpServer::start(vec![
            MockResponse::json(200, r#"{"text":"raw Ear"}"#),
            MockResponse::json(503, r#"{"error":"failure"}"#),
        ]);
        let directory = tempfile::tempdir().expect("tempdir");
        let paste = Arc::new(MockPaste::default());
        let executor = executor(&directory, &server, paste.clone());
        let record = executor
            .execute(dictation(&server, true), AudioClip::new(vec![0.1; 1_600]))
            .await;
        assert_eq!(record.status, DictationStatus::Failed);
        assert_eq!(record.raw_transcript.as_deref(), Some("raw Ear"));
        assert!(record.final_text.is_none());
    }

    #[tokio::test]
    async fn dont_save_audio_removes_wav_after_processing() {
        let server = MockHttpServer::start(vec![MockResponse::json(200, r#"{"text":"raw Ear"}"#)]);
        let directory = tempfile::tempdir().expect("tempdir");
        let paste = Arc::new(MockPaste::default());
        let executor = executor(&directory, &server, paste);
        let config = JsonConfigStore::new(directory.path()).expect("config");
        let mut settings = config.load_settings().expect("settings");
        settings.retention.save_audio_files = false;
        config.save_settings(&settings).expect("save settings");
        let record = executor
            .execute(dictation(&server, false), AudioClip::new(vec![0.1; 1_600]))
            .await;
        assert_eq!(
            record.status,
            DictationStatus::Completed,
            "dictation failed with: {:?}",
            record.error_message
        );
        assert!(record.audio_path.is_none());
        assert!(!directory
            .path()
            .join("audio")
            .join(format!("{}.wav", record.id))
            .exists());
    }

    #[tokio::test]
    async fn paste_failure_preserves_final_text_and_audio_for_recovery() {
        let server = MockHttpServer::start(vec![
            MockResponse::json(200, r#"{"text":"raw Ear"}"#),
            MockResponse::json(
                200,
                r#"{"choices":[{"message":{"content":"clean Ear"}}],"usage":{"prompt_tokens":10,"completion_tokens":4}}"#,
            ),
        ]);
        let directory = tempfile::tempdir().expect("tempdir");
        let paste = Arc::new(MockPaste {
            values: Mutex::new(Vec::new()),
            fail: true,
        });
        let executor = executor(&directory, &server, paste);
        let record = executor
            .execute(dictation(&server, true), AudioClip::new(vec![0.1; 1_600]))
            .await;
        assert_eq!(record.status, DictationStatus::Failed);
        assert_eq!(record.raw_transcript.as_deref(), Some("raw Ear"));
        assert_eq!(record.final_text.as_deref(), Some("clean World"));
        assert!(record
            .error_message
            .expect("error")
            .contains("paste rejected"));
        assert!(std::path::Path::new(&record.audio_path.expect("audio")).exists());
    }

    #[tokio::test]
    async fn local_offline_whisper_dictation_works_without_providers_json_and_costs_zero() {
        struct LocalMockLoader;
        struct LocalMockEngine;
        impl crate::models::manager::LoadedSpeechEngine for LocalMockEngine {
            fn transcribe(
                &mut self,
                _samples: &[f32],
                params: &crate::models::LocalTranscribeParams,
            ) -> EarResult<String> {
                assert!(params.vocabulary_hints.contains(&"Ear".to_string()));
                Ok("offline Ear transcript".to_string())
            }
        }
        impl crate::models::manager::ModelEngineLoader for LocalMockLoader {
            fn is_engine_compiled(&self, _engine: crate::domain::LocalModelEngine) -> bool {
                true
            }
            fn accelerator_label(&self, _engine: crate::domain::LocalModelEngine) -> String {
                "MockCPU".to_string()
            }
            fn load(
                &self,
                _spec: &crate::models::catalog::LocalModelSpec,
                _path: &std::path::Path,
            ) -> EarResult<Box<dyn crate::models::manager::LoadedSpeechEngine>> {
                Ok(Box::new(LocalMockEngine))
            }
        }

        let directory = tempfile::tempdir().expect("tempdir");
        let config = Arc::new(JsonConfigStore::new(directory.path()).expect("config"));
        config
            .save_vocabulary(&[crate::domain::VocabularyEntry {
                id: "ear".to_string(),
                term: "Ear".to_string(),
                note: None,
            }])
            .expect("vocabulary");
        let models_dir = directory.path().join("models");
        let spec = crate::models::catalog::LocalModelSpec {
            id: "whisper-tiny".to_string(),
            display_name: "Whisper Tiny".to_string(),
            engine: crate::domain::LocalModelEngine::Whisper,
            quantization: "F16".to_string(),
            disk_size_mb: 75,
            estimated_ram_mb: 250,
            languages: "100+ languages".to_string(),
            artifacts: vec![crate::models::catalog::ModelArtifact {
                relative_path: "ggml-tiny.bin".to_string(),
                url: "http://127.0.0.1/ggml-tiny.bin".to_string(),
                size_bytes: 5,
                sha256: String::new(),
            }],
        };
        let weight_path =
            crate::models::catalog::artifact_target_path(&models_dir, &spec, &spec.artifacts[0])
                .expect("weight path");
        std::fs::create_dir_all(weight_path.parent().expect("parent")).expect("mkdir");
        std::fs::write(&weight_path, b"12345").expect("write mock weight");

        let models = Arc::new(ModelManager::new_with_loader(
            config.clone(),
            models_dir,
            vec![spec],
            Arc::new(LocalMockLoader),
        ));
        let paste = Arc::new(MockPaste::default());
        let executor = DictationExecutor::new(
            directory.path().to_path_buf(),
            Arc::new(
                SqliteHistoryStore::open(directory.path().join("history.sqlite")).expect("history"),
            ),
            config,
            Arc::new(MockSecrets::default()),
            paste.clone(),
        )
        .with_models(models);

        let mut raw_mode = starter_modes()
            .into_iter()
            .find(|mode| mode.id == "raw-voice")
            .expect("raw-voice");
        raw_mode.voice_model.model_id = "whisper-tiny".to_string();

        let record = executor
            .execute(
                ActiveDictation::new(raw_mode, None, None),
                AudioClip::new(vec![0.1; 1_600]),
            )
            .await;

        assert_eq!(
            record.status,
            DictationStatus::Completed,
            "local dictation failed: {:?}",
            record.error_message
        );
        assert_eq!(
            record.raw_transcript.as_deref(),
            Some("offline Ear transcript")
        );
        assert_eq!(record.final_text.as_deref(), Some("offline Ear transcript"));
        assert_eq!(record.metrics.estimated_cost_usd, Some(0.0));
        assert_eq!(
            paste.values.lock().expect("paste").as_slice(),
            &["offline Ear transcript"]
        );
    }
}
