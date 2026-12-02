use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
    time::Instant,
};

use async_trait::async_trait;
use chrono::Utc;
use uuid::Uuid;

use crate::{
    audio::AudioClip,
    domain::{
        ActiveAppInfo, DictationMetrics, DictationRecord, DictationStatus, Mode,
        ModeContextSettings, PipelineState, ProviderConfig, SttProviderKind, VocabularyEntry,
        VoiceModelRef,
    },
    error::{EarError, EarResult},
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

        let stage = match self
            .run_stt_and_update(&mut record, &dictation.mode.voice_model, &audio)
            .await
        {
            Ok(outcome) => outcome,
            Err(error) => return self.fail(record, error, started),
        };
        if let Err(error) = self.history.update(&record) {
            return self.fail(record, error, started);
        }

        stage_sink.on_stage(PipelineState::PostProcessing).await;

        let post = match self
            .run_postprocess(
                &dictation.mode,
                record.raw_transcript.as_deref().unwrap_or_default(),
                dictation
                    .active_app
                    .as_ref()
                    .map(|app| app.app_name.as_str()),
                dictation
                    .active_app
                    .as_ref()
                    .and_then(|app| app.window_title.as_deref()),
                dictation.selected_text.as_deref(),
                &stage.vocabulary,
                &stage.providers,
            )
            .await
        {
            Ok(post) => post,
            Err(error) => return self.fail(record, error, started),
        };
        self.apply_postprocess_to_record(&mut record, &dictation.mode, audio.duration_ms, post);
        if let Err(error) = self.history.update(&record) {
            return self.fail(record, error, started);
        }

        let settings = match self.config.load_settings() {
            Ok(settings) => settings,
            Err(error) => return self.fail(record, error, started),
        };
        stage_sink.on_stage(PipelineState::Delivering).await;
        if let Err(error) = self.paste.paste_text(
            record.final_text.as_deref().unwrap_or_default(),
            settings.clipboard_restore_delay_ms,
        ) {
            return self.fail(record, error, started);
        }
        record.status = DictationStatus::Completed;
        record.metrics.total_latency_ms = started.elapsed().as_millis() as u64;
        if let Err(error) = self.history.update(&record) {
            return self.fail(record, error, started);
        }
        self.finish_audio_retention(record, &settings)
    }

    /// Re-run STT+LLM (when `override_voice_model` is provided or `raw_transcript` is empty)
    /// or LLM/replacements-only using the stored `raw_transcript`, updating SQLite + FTS5
    /// without re-pasting into the foreground application.
    pub async fn reprocess(
        &self,
        record_id: &str,
        override_voice_model: Option<VoiceModelRef>,
        override_mode_id: Option<&str>,
    ) -> EarResult<DictationRecord> {
        let started = Instant::now();
        let existing = self
            .history
            .get_by_id(record_id)?
            .ok_or_else(|| EarError::Storage(format!("dictation '{record_id}' does not exist")))?;
        let mut record = existing.clone();

        let mode = self.resolve_reprocess_mode(&existing, override_mode_id)?;
        record.mode_id = mode.id.clone();
        record.mode_name = mode.name.clone();

        let needs_stt = override_voice_model.is_some()
            || record
                .raw_transcript
                .as_deref()
                .map(str::trim)
                .unwrap_or("")
                .is_empty();

        let (vocabulary, providers) = if needs_stt {
            let audio_path = self.validated_record_audio_path(&existing)?;
            let audio = AudioClip::from_wav_file(&audio_path)?;
            record.metrics.audio_duration_ms = audio.duration_ms;
            let target_voice = if let Some(voice) = override_voice_model {
                voice
            } else if override_mode_id.is_some()
                || (mode.voice_model.provider_id == existing.stt_provider
                    && mode.voice_model.model_id == existing.stt_model)
            {
                mode.voice_model.clone()
            } else {
                let providers = self.config.list_providers().unwrap_or_default();
                voice_model_from_record(&existing, &mode.voice_model, &providers)
            };
            match self
                .run_stt_and_update(&mut record, &target_voice, &audio)
                .await
            {
                Ok(stage) => {
                    if existing.status == DictationStatus::Failed {
                        let _ = self.history.update(&record);
                    }
                    (stage.vocabulary, stage.providers)
                }
                Err(error) => {
                    if existing.status == DictationStatus::Failed {
                        record.error_message = Some(error.to_string());
                        let _ = self.history.update(&record);
                    }
                    return Err(error);
                }
            }
        } else {
            (
                self.config.load_vocabulary()?,
                self.config.list_providers()?,
            )
        };

        let raw_transcript = record
            .raw_transcript
            .clone()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| {
                EarError::Stt("no raw transcript is available to reprocess".to_string())
            })?;

        let post = match self
            .run_postprocess(
                &mode,
                &raw_transcript,
                record.active_app_name.as_deref(),
                None,
                record.selected_text.as_deref(),
                &vocabulary,
                &providers,
            )
            .await
        {
            Ok(post) => post,
            Err(error) => {
                if existing.status == DictationStatus::Failed {
                    record.error_message = Some(error.to_string());
                    let _ = self.history.update(&record);
                }
                return Err(error);
            }
        };

        let audio_duration_ms = record.metrics.audio_duration_ms;
        self.apply_postprocess_to_record(&mut record, &mode, audio_duration_ms, post);
        record.status = DictationStatus::Completed;
        record.error_message = None;
        record.metrics.total_latency_ms = started.elapsed().as_millis() as u64;
        self.history.update(&record)?;
        Ok(record)
    }

    async fn run_stt_and_update(
        &self,
        record: &mut DictationRecord,
        voice_model: &VoiceModelRef,
        audio: &AudioClip,
    ) -> EarResult<SttStageData> {
        let vocabulary = self.config.load_vocabulary()?;
        let providers = self.config.list_providers()?;
        let stt = resolve_stt_provider(
            voice_model,
            &providers,
            self.secrets.as_ref(),
            self.models.clone(),
        )?;
        let stt_response = stt
            .transcribe(SttRequest {
                audio: audio.clone(),
                model_id: voice_model.model_id.clone(),
                language: voice_model.language.clone(),
                translate_to_english: voice_model.translate_to_english,
                vocabulary_hints: vocabulary.iter().map(|entry| entry.term.clone()).collect(),
            })
            .await?;

        record.stt_provider = voice_model.provider_id.clone();
        record.stt_model = voice_model.model_id.clone();
        record.raw_transcript = Some(stt_response.text);
        record.metrics.stt_latency_ms = stt_response.latency_ms;

        Ok(SttStageData {
            vocabulary,
            providers,
        })
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_postprocess(
        &self,
        mode: &Mode,
        raw_transcript: &str,
        active_app_name: Option<&str>,
        active_window_title: Option<&str>,
        selected_text: Option<&str>,
        vocabulary: &[VocabularyEntry],
        providers: &[ProviderConfig],
    ) -> EarResult<PostprocessData> {
        let mut final_text = raw_transcript.to_string();
        let mut llm_latency_ms = 0;
        let mut input_tokens = None;
        let mut output_tokens = None;

        if let Some(llm_model) = &mode.llm_model {
            let llm_config = providers
                .iter()
                .find(|provider| provider.id == llm_model.provider_id)
                .ok_or_else(|| {
                    EarError::Config(format!(
                        "LLM provider '{}' is not configured",
                        llm_model.provider_id
                    ))
                })?;
            let llm = llm_provider(llm_config, self.secrets.as_ref())?;
            let prompt = compose_prompt(
                mode,
                raw_transcript,
                vocabulary,
                &PromptContext {
                    active_app_name: active_app_name.map(ToOwned::to_owned),
                    active_window_title: active_window_title.map(ToOwned::to_owned),
                    selected_text: selected_text.map(ToOwned::to_owned),
                },
            );
            let llm_response = llm
                .complete(LlmRequest {
                    model_id: llm_model.model_id.clone(),
                    system_prompt: prompt.system_prompt,
                    user_prompt: prompt.user_prompt,
                    max_tokens: None,
                })
                .await?;
            final_text = llm_response.text;
            llm_latency_ms = llm_response.latency_ms;
            input_tokens = llm_response.usage.input_tokens;
            output_tokens = llm_response.usage.output_tokens;
        }

        let replacements = self.config.load_replacements()?;
        final_text = apply_replacements(&final_text, &replacements)?
            .trim()
            .to_string();
        if final_text.is_empty() {
            return Err(EarError::Stt("no transcript text was produced".to_string()));
        }

        Ok(PostprocessData {
            final_text,
            llm_latency_ms,
            input_tokens,
            output_tokens,
        })
    }

    fn apply_postprocess_to_record(
        &self,
        record: &mut DictationRecord,
        mode: &Mode,
        audio_duration_ms: u64,
        post: PostprocessData,
    ) {
        record.llm_provider = mode
            .llm_model
            .as_ref()
            .map(|model| model.provider_id.clone());
        record.llm_model = mode.llm_model.as_ref().map(|model| model.model_id.clone());
        record.final_text = Some(post.final_text);
        record.metrics.llm_latency_ms = post.llm_latency_ms;
        record.metrics.input_tokens = post.input_tokens;
        record.metrics.output_tokens = post.output_tokens;
        record.metrics.estimated_cost_usd = self
            .config
            .load_pricing()
            .map(PricingCatalog::from_value)
            .ok()
            .and_then(|pricing| {
                pricing.total_cost_usd(
                    &record.stt_model,
                    audio_duration_ms,
                    mode.llm_model.as_ref().map(|model| {
                        (
                            model.provider_id.as_str(),
                            model.model_id.as_str(),
                            post.input_tokens,
                            post.output_tokens,
                        )
                    }),
                )
            });
    }

    fn resolve_reprocess_mode(
        &self,
        record: &DictationRecord,
        override_mode_id: Option<&str>,
    ) -> EarResult<Mode> {
        let modes = self.config.list_modes()?;
        if let Some(target_id) = override_mode_id {
            return modes
                .into_iter()
                .find(|mode| mode.id == target_id)
                .ok_or_else(|| EarError::Config(format!("Mode '{target_id}' does not exist")));
        }
        if let Some(existing_mode) = modes.into_iter().find(|mode| mode.id == record.mode_id) {
            return Ok(existing_mode);
        }
        let providers = self.config.list_providers().unwrap_or_default();
        let default_voice = VoiceModelRef {
            provider_id: record.stt_provider.clone(),
            provider_kind: SttProviderKind::OpenaiCompat,
            model_id: record.stt_model.clone(),
            language: "auto".to_string(),
            translate_to_english: false,
        };
        Ok(Mode {
            id: record.mode_id.clone(),
            name: record.mode_name.clone(),
            built_in: false,
            icon: "mic".to_string(),
            voice_model: voice_model_from_record(record, &default_voice, &providers),
            llm_model: None,
            system_prompt: String::new(),
            tone: None,
            context: ModeContextSettings::default(),
            activation_rules: Vec::new(),
        })
    }

    fn validated_record_audio_path(&self, record: &DictationRecord) -> EarResult<PathBuf> {
        let raw_path = record.audio_path.as_deref().ok_or_else(|| {
            EarError::Config("saved WAV audio is unavailable for this dictation".to_string())
        })?;
        validated_audio_file(&self.data_dir, raw_path)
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

struct SttStageData {
    vocabulary: Vec<VocabularyEntry>,
    providers: Vec<ProviderConfig>,
}

struct PostprocessData {
    final_text: String,
    llm_latency_ms: u64,
    input_tokens: Option<u64>,
    output_tokens: Option<u64>,
}

pub(crate) fn validated_audio_file(data_dir: &Path, raw_path: &str) -> EarResult<PathBuf> {
    let audio_dir = fs::canonicalize(data_dir.join("audio"))
        .map_err(|_| EarError::Config("saved WAV audio directory is unavailable".to_string()))?;
    let candidate = PathBuf::from(raw_path);
    let canonical = fs::canonicalize(candidate).map_err(|error| {
        EarError::Audio(format!("saved WAV audio file is unavailable: {error}"))
    })?;
    if !canonical.starts_with(&audio_dir) {
        return Err(EarError::Config(
            "refusing to read audio outside Ear's audio directory".to_string(),
        ));
    }
    Ok(canonical)
}

fn voice_model_from_record(
    record: &DictationRecord,
    mode_voice: &VoiceModelRef,
    providers: &[ProviderConfig],
) -> VoiceModelRef {
    let provider_kind = providers
        .iter()
        .find(|provider| provider.id == record.stt_provider)
        .and_then(|provider| match provider.kind {
            crate::domain::ProviderKind::LocalWhisper => Some(SttProviderKind::LocalWhisper),
            crate::domain::ProviderKind::LocalParakeet => Some(SttProviderKind::LocalParakeet),
            crate::domain::ProviderKind::Openai => Some(SttProviderKind::Openai),
            crate::domain::ProviderKind::Gemini => Some(SttProviderKind::Gemini),
            crate::domain::ProviderKind::OpenaiCompat => Some(SttProviderKind::OpenaiCompat),
            crate::domain::ProviderKind::Anthropic | crate::domain::ProviderKind::Ollama => None,
        })
        .unwrap_or(match record.stt_provider.as_str() {
            "local-parakeet" => SttProviderKind::LocalParakeet,
            "openai" => SttProviderKind::Openai,
            "gemini" => SttProviderKind::Gemini,
            "local-whisper" => SttProviderKind::LocalWhisper,
            _ => SttProviderKind::OpenaiCompat,
        });

    let same_provider = mode_voice.provider_id == record.stt_provider;
    VoiceModelRef {
        provider_id: record.stt_provider.clone(),
        provider_kind,
        model_id: record.stt_model.clone(),
        language: if same_provider {
            mode_voice.language.clone()
        } else {
            "auto".to_string()
        },
        translate_to_english: same_provider && mode_voice.translate_to_english,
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

    #[tokio::test]
    async fn reprocess_recovers_failed_stt_from_wav_and_syncs_fts5() {
        let directory = tempfile::tempdir().expect("tempdir");
        let stt_server = MockHttpServer::start(vec![
            MockResponse::json(500, r#"{"error":{"message":"temporary outage"}}"#),
            MockResponse::json(200, r#"{"text":"recovered stt dictation"}"#),
        ]);
        let config = Arc::new(JsonConfigStore::new(directory.path()).expect("config"));
        config
            .save_provider(&ProviderConfig {
                id: "openai".to_string(),
                display_name: "OpenAI".to_string(),
                kind: ProviderKind::Openai,
                capabilities: vec![ProviderCapability::Stt, ProviderCapability::Llm],
                base_url: Some(format!("{}/v1", stt_server.url())),
                default_model: Some("gpt-4o-mini-transcribe".to_string()),
                requires_api_key: true,
                has_api_key: true,
            })
            .expect("provider");
        let secrets = Arc::new(MockSecrets::default());
        secrets
            .set_secret("openai", "sk-reprocess-stt")
            .expect("secret");
        let history = Arc::new(
            SqliteHistoryStore::open(directory.path().join("history.sqlite")).expect("history"),
        );
        let paste = Arc::new(MockPaste::default());
        let executor = DictationExecutor::new(
            directory.path().to_path_buf(),
            history.clone(),
            config,
            secrets,
            paste.clone(),
        );

        let mut mode = starter_modes()
            .into_iter()
            .find(|item| item.id == "raw-voice")
            .expect("raw-voice");
        mode.voice_model = VoiceModelRef {
            provider_id: "openai".to_string(),
            provider_kind: SttProviderKind::Openai,
            model_id: "gpt-4o-mini-transcribe".to_string(),
            language: "en".to_string(),
            translate_to_english: false,
        };

        let failed = executor
            .execute(
                ActiveDictation::new(mode, None, None),
                AudioClip::new(vec![0.1; 1_600]),
            )
            .await;
        assert_eq!(failed.status, DictationStatus::Failed);
        assert!(failed.raw_transcript.is_none());
        assert!(failed.audio_path.is_some());

        let recovered = executor
            .reprocess(&failed.id, None, None)
            .await
            .expect("reprocess should recover failed STT");
        assert_eq!(recovered.status, DictationStatus::Completed);
        assert!(recovered.error_message.is_none());
        assert_eq!(
            recovered.raw_transcript.as_deref(),
            Some("recovered stt dictation")
        );
        assert_eq!(
            recovered.final_text.as_deref(),
            Some("recovered stt dictation")
        );
        // Reprocessing from history does not re-paste over the foreground app.
        assert!(paste.values.lock().expect("paste").is_empty());

        let fts_hits = history
            .search(&crate::domain::HistoryQuery {
                query: Some("recovered".to_string()),
                ..Default::default()
            })
            .expect("fts search");
        assert_eq!(fts_hits.len(), 1);
        assert_eq!(fts_hits[0].id, recovered.id);
    }

    #[tokio::test]
    async fn reprocess_runs_llm_only_on_saved_raw_and_supports_voice_model_override() {
        let directory = tempfile::tempdir().expect("tempdir");
        let server = MockHttpServer::start(vec![
            MockResponse::json(200, r#"{"text":"initial whisper raw text"}"#),
            MockResponse::json(500, r#"{"error":{"message":"llm quota"}}"#),
            MockResponse::json(
                200,
                r#"{"choices":[{"message":{"content":"Polished Ear paragraph"}}],"usage":{"prompt_tokens":18,"completion_tokens":7}}"#,
            ),
            MockResponse::json(200, r#"{"text":"retranscribed crystal audio"}"#),
            MockResponse::json(
                200,
                r#"{"choices":[{"message":{"content":"Clean email draft"}}],"usage":{"prompt_tokens":20,"completion_tokens":5}}"#,
            ),
        ]);
        let config = Arc::new(JsonConfigStore::new(directory.path()).expect("config"));
        config
            .save_provider(&ProviderConfig {
                id: "openai".to_string(),
                display_name: "OpenAI".to_string(),
                kind: ProviderKind::Openai,
                capabilities: vec![ProviderCapability::Stt, ProviderCapability::Llm],
                base_url: Some(format!("{}/v1", server.url())),
                default_model: Some("gpt-4.1-mini".to_string()),
                requires_api_key: true,
                has_api_key: true,
            })
            .expect("provider");
        let secrets = Arc::new(MockSecrets::default());
        secrets
            .set_secret("openai", "sk-reprocess-llm")
            .expect("secret");
        let history = Arc::new(
            SqliteHistoryStore::open(directory.path().join("history.sqlite")).expect("history"),
        );
        let paste = Arc::new(MockPaste::default());
        let executor = DictationExecutor::new(
            directory.path().to_path_buf(),
            history.clone(),
            config,
            secrets,
            paste,
        );

        let mut email_mode = starter_modes()
            .into_iter()
            .find(|item| item.id == "email")
            .expect("email");
        email_mode.voice_model = VoiceModelRef {
            provider_id: "openai".to_string(),
            provider_kind: SttProviderKind::Openai,
            model_id: "gpt-4o-mini-transcribe".to_string(),
            language: "en".to_string(),
            translate_to_english: false,
        };

        let failed_llm = executor
            .execute(
                ActiveDictation::new(email_mode, None, None),
                AudioClip::new(vec![0.1; 1_600]),
            )
            .await;
        assert_eq!(failed_llm.status, DictationStatus::Failed);
        assert_eq!(
            failed_llm.raw_transcript.as_deref(),
            Some("initial whisper raw text")
        );

        // First reprocess: no voice override + existing raw_transcript -> LLM-only path.
        let llm_recovered = executor
            .reprocess(&failed_llm.id, None, Some("email"))
            .await
            .expect("llm-only reprocess recovers");
        assert_eq!(llm_recovered.status, DictationStatus::Completed);
        assert_eq!(
            llm_recovered.raw_transcript.as_deref(),
            Some("initial whisper raw text")
        );
        assert_eq!(
            llm_recovered.final_text.as_deref(),
            Some("Polished Ear paragraph")
        );
        assert_eq!(llm_recovered.metrics.input_tokens, Some(18));
        assert_eq!(llm_recovered.metrics.output_tokens, Some(7));

        // Second reprocess: explicit VoiceModelRef override -> re-runs STT + LLM from WAV.
        let stt_reran = executor
            .reprocess(
                &failed_llm.id,
                Some(VoiceModelRef {
                    provider_id: "openai".to_string(),
                    provider_kind: SttProviderKind::Openai,
                    model_id: "whisper-1".to_string(),
                    language: "en".to_string(),
                    translate_to_english: false,
                }),
                Some("email"),
            )
            .await
            .expect("voice override reprocess succeeds");
        assert_eq!(stt_reran.stt_model, "whisper-1");
        assert_eq!(
            stt_reran.raw_transcript.as_deref(),
            Some("retranscribed crystal audio")
        );
        assert_eq!(stt_reran.final_text.as_deref(), Some("Clean email draft"));

        let fts_hits = history
            .search(&crate::domain::HistoryQuery {
                query: Some("Clean".to_string()),
                ..Default::default()
            })
            .expect("fts updated");
        assert_eq!(fts_hits.len(), 1);
    }
}
