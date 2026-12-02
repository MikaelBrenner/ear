use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex as StdMutex},
    time::{Duration, Instant},
};

use tokio::sync::Mutex;

use crate::{
    domain::{LocalModelEngine, LocalModelInfo},
    error::{EarError, EarResult},
    models::{
        catalog::{
            is_spec_downloaded, local_model_catalog, model_load_path, validate_model_id,
            LocalModelSpec,
        },
        downloader::{
            delete_model_artifacts, download_model_spec, DownloadControl, ModelDownloadSink,
        },
    },
    storage::ConfigStore,
};

#[derive(Debug, Clone, Default)]
pub struct LocalTranscribeParams {
    pub language: Option<String>,
    pub translate_to_english: bool,
    pub vocabulary_hints: Vec<String>,
}

pub trait LoadedSpeechEngine: Send {
    fn transcribe(&mut self, samples: &[f32], params: &LocalTranscribeParams) -> EarResult<String>;
}

pub trait ModelEngineLoader: Send + Sync {
    fn is_engine_compiled(&self, engine: LocalModelEngine) -> bool;
    fn accelerator_label(&self, engine: LocalModelEngine) -> String;
    fn load(&self, spec: &LocalModelSpec, path: &Path) -> EarResult<Box<dyn LoadedSpeechEngine>>;
}

pub struct NativeModelLoader;

impl ModelEngineLoader for NativeModelLoader {
    fn is_engine_compiled(&self, engine: LocalModelEngine) -> bool {
        match engine {
            LocalModelEngine::Whisper => cfg!(feature = "local-whisper"),
            LocalModelEngine::Parakeet => cfg!(feature = "local-parakeet"),
        }
    }

    fn accelerator_label(&self, engine: LocalModelEngine) -> String {
        match engine {
            LocalModelEngine::Whisper => whisper_accelerator_label(),
            LocalModelEngine::Parakeet => parakeet_accelerator_label(),
        }
    }

    fn load(&self, spec: &LocalModelSpec, path: &Path) -> EarResult<Box<dyn LoadedSpeechEngine>> {
        match spec.engine {
            LocalModelEngine::Whisper => load_whisper_engine(path),
            LocalModelEngine::Parakeet => load_parakeet_engine(path),
        }
    }
}

fn whisper_accelerator_label() -> String {
    #[cfg(not(feature = "local-whisper"))]
    {
        "Disabled (build feature off)".to_string()
    }
    #[cfg(all(feature = "local-whisper", feature = "gpu-vulkan"))]
    {
        let devices = transcribe_rs::whisper_cpp::gpu::list_gpu_devices();
        if let Some(first) = devices.first() {
            format!("Vulkan ({})", first.name)
        } else {
            "CPU (Vulkan fallback)".to_string()
        }
    }
    #[cfg(all(
        feature = "local-whisper",
        feature = "gpu-metal",
        not(feature = "gpu-vulkan")
    ))]
    {
        let devices = transcribe_rs::whisper_cpp::gpu::list_gpu_devices();
        if devices.is_empty() {
            "CPU (Metal fallback)".to_string()
        } else {
            "Metal".to_string()
        }
    }
    #[cfg(all(
        feature = "local-whisper",
        not(feature = "gpu-vulkan"),
        not(feature = "gpu-metal")
    ))]
    {
        "CPU".to_string()
    }
}

fn parakeet_accelerator_label() -> String {
    #[cfg(not(feature = "local-parakeet"))]
    {
        "Disabled (build feature off)".to_string()
    }
    #[cfg(all(feature = "local-parakeet", feature = "gpu-directml"))]
    {
        "DirectML".to_string()
    }
    #[cfg(all(
        feature = "local-parakeet",
        feature = "gpu-coreml",
        not(feature = "gpu-directml")
    ))]
    {
        "CoreML".to_string()
    }
    #[cfg(all(
        feature = "local-parakeet",
        not(feature = "gpu-directml"),
        not(feature = "gpu-coreml")
    ))]
    {
        "CPU".to_string()
    }
}

#[cfg(feature = "local-whisper")]
struct WhisperLoadedEngine {
    engine: transcribe_rs::whisper_cpp::WhisperEngine,
}

#[cfg(feature = "local-whisper")]
impl LoadedSpeechEngine for WhisperLoadedEngine {
    fn transcribe(&mut self, samples: &[f32], params: &LocalTranscribeParams) -> EarResult<String> {
        let language = params
            .language
            .as_deref()
            .map(str::trim)
            .filter(|lang| !lang.is_empty() && *lang != "auto")
            .map(ToOwned::to_owned);
        let initial_prompt =
            (!params.vocabulary_hints.is_empty()).then(|| params.vocabulary_hints.join(", "));
        let inference_params = transcribe_rs::whisper_cpp::WhisperInferenceParams {
            language,
            translate: params.translate_to_english,
            initial_prompt,
            ..Default::default()
        };
        let result = self
            .engine
            .transcribe_with(samples, &inference_params)
            .map_err(|error| EarError::Stt(format!("Whisper inference failed: {error}")))?;
        Ok(result.text.trim().to_string())
    }
}

#[cfg(feature = "local-whisper")]
fn load_whisper_engine(path: &Path) -> EarResult<Box<dyn LoadedSpeechEngine>> {
    use transcribe_rs::whisper_cpp::{WhisperEngine, WhisperLoadParams};
    let use_gpu = cfg!(any(feature = "gpu-vulkan", feature = "gpu-metal"));
    let engine = if use_gpu {
        match WhisperEngine::load_with_params(
            path,
            WhisperLoadParams {
                use_gpu: true,
                ..Default::default()
            },
        ) {
            Ok(engine) => engine,
            Err(gpu_error) => {
                tracing::warn!(%gpu_error, "GPU Whisper load failed; falling back to CPU");
                WhisperEngine::load_with_params(
                    path,
                    WhisperLoadParams {
                        use_gpu: false,
                        ..Default::default()
                    },
                )
                .map_err(|error| {
                    EarError::Model(format!("failed to load Whisper model: {error}"))
                })?
            }
        }
    } else {
        WhisperEngine::load_with_params(
            path,
            WhisperLoadParams {
                use_gpu: false,
                ..Default::default()
            },
        )
        .map_err(|error| EarError::Model(format!("failed to load Whisper model: {error}")))?
    };
    Ok(Box::new(WhisperLoadedEngine { engine }))
}

#[cfg(not(feature = "local-whisper"))]
fn load_whisper_engine(_path: &Path) -> EarResult<Box<dyn LoadedSpeechEngine>> {
    Err(EarError::NotImplemented(
        "local Whisper support is disabled (enable Cargo feature `local-whisper`)",
    ))
}

#[cfg(feature = "local-parakeet")]
struct ParakeetLoadedEngine {
    model: transcribe_rs::onnx::parakeet::ParakeetModel,
}

#[cfg(feature = "local-parakeet")]
impl LoadedSpeechEngine for ParakeetLoadedEngine {
    fn transcribe(
        &mut self,
        samples: &[f32],
        _params: &LocalTranscribeParams,
    ) -> EarResult<String> {
        let result = self
            .model
            .transcribe_with(samples, &Default::default())
            .map_err(|error| EarError::Stt(format!("Parakeet inference failed: {error}")))?;
        Ok(result.text.trim().to_string())
    }
}

#[cfg(feature = "local-parakeet")]
fn load_parakeet_engine(path: &Path) -> EarResult<Box<dyn LoadedSpeechEngine>> {
    use transcribe_rs::{
        onnx::{parakeet::ParakeetModel, Quantization},
        set_ort_accelerator, OrtAccelerator,
    };
    #[cfg(feature = "gpu-directml")]
    let preferred = OrtAccelerator::DirectMl;
    #[cfg(all(feature = "gpu-coreml", not(feature = "gpu-directml")))]
    let preferred = OrtAccelerator::CoreMl;
    #[cfg(all(not(feature = "gpu-directml"), not(feature = "gpu-coreml")))]
    let preferred = OrtAccelerator::CpuOnly;

    set_ort_accelerator(preferred);
    let model = match ParakeetModel::load(path, &Quantization::Int8) {
        Ok(model) => model,
        Err(accel_error) if preferred != OrtAccelerator::CpuOnly => {
            tracing::warn!(%accel_error, "accelerated Parakeet load failed; falling back to CPU");
            set_ort_accelerator(OrtAccelerator::CpuOnly);
            ParakeetModel::load(path, &Quantization::Int8).map_err(|error| {
                EarError::Model(format!("failed to load Parakeet model: {error}"))
            })?
        }
        Err(error) => {
            return Err(EarError::Model(format!(
                "failed to load Parakeet model: {error}"
            )))
        }
    };
    Ok(Box::new(ParakeetLoadedEngine { model }))
}

#[cfg(not(feature = "local-parakeet"))]
fn load_parakeet_engine(_path: &Path) -> EarResult<Box<dyn LoadedSpeechEngine>> {
    Err(EarError::NotImplemented(
        "local Parakeet support is disabled (enable Cargo feature `local-parakeet`)",
    ))
}

struct LoadedSlot {
    model_id: String,
    last_used: Instant,
    engine: Box<dyn LoadedSpeechEngine>,
}

pub struct ModelManager {
    config: Arc<dyn ConfigStore>,
    default_models_dir: PathBuf,
    catalog: Vec<LocalModelSpec>,
    loader: Arc<dyn ModelEngineLoader>,
    loaded: Arc<Mutex<Option<LoadedSlot>>>,
    downloads: Arc<StdMutex<HashMap<String, Arc<DownloadControl>>>>,
}

impl ModelManager {
    pub fn new(config: Arc<dyn ConfigStore>, default_models_dir: PathBuf) -> Self {
        Self::new_with_loader(
            config,
            default_models_dir,
            local_model_catalog(),
            Arc::new(NativeModelLoader),
        )
    }

    pub fn new_with_loader(
        config: Arc<dyn ConfigStore>,
        default_models_dir: PathBuf,
        catalog: Vec<LocalModelSpec>,
        loader: Arc<dyn ModelEngineLoader>,
    ) -> Self {
        Self {
            config,
            default_models_dir,
            catalog,
            loader,
            loaded: Arc::new(Mutex::new(None)),
            downloads: Arc::new(StdMutex::new(HashMap::new())),
        }
    }

    pub fn models_root(&self) -> EarResult<PathBuf> {
        let settings = self.config.load_settings()?;
        Ok(settings
            .models_dir
            .as_deref()
            .map(str::trim)
            .filter(|dir| !dir.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| self.default_models_dir.clone()))
    }

    pub async fn list_models(&self) -> EarResult<Vec<LocalModelInfo>> {
        let models_root = self.models_root()?;
        let loaded_id = self
            .loaded
            .lock()
            .await
            .as_ref()
            .map(|slot| slot.model_id.clone());
        Ok(self
            .catalog
            .iter()
            .map(|spec| LocalModelInfo {
                id: spec.id.clone(),
                display_name: spec.display_name.clone(),
                engine: spec.engine,
                quantization: spec.quantization.clone(),
                disk_size_mb: spec.disk_size_mb,
                estimated_ram_mb: spec.estimated_ram_mb,
                languages: spec.languages.clone(),
                downloaded: is_spec_downloaded(&models_root, spec),
                loaded: loaded_id.as_deref() == Some(spec.id.as_str()),
                accelerator: Some(self.loader.accelerator_label(spec.engine)),
            })
            .collect())
    }

    pub fn check_ready(&self, engine: LocalModelEngine, model_id: &str) -> EarResult<()> {
        let spec = self.find_spec(engine, model_id)?;
        if !self.loader.is_engine_compiled(engine) {
            return Err(EarError::NotImplemented(match engine {
                LocalModelEngine::Whisper => {
                    "local Whisper support is disabled (compile with --features local-whisper)"
                }
                LocalModelEngine::Parakeet => {
                    "local Parakeet support is disabled (compile with --features local-parakeet)"
                }
            }));
        }
        let models_root = self.models_root()?;
        if !is_spec_downloaded(&models_root, spec) {
            return Err(EarError::Model(format!(
                "local model '{}' is not downloaded yet",
                spec.id
            )));
        }
        Ok(())
    }

    pub async fn transcribe(
        &self,
        engine: LocalModelEngine,
        model_id: &str,
        samples: Vec<f32>,
        params: LocalTranscribeParams,
    ) -> EarResult<String> {
        let spec = self.find_spec(engine, model_id)?.clone();
        if !self.loader.is_engine_compiled(engine) {
            return Err(EarError::NotImplemented(match engine {
                LocalModelEngine::Whisper => {
                    "local Whisper support is disabled (compile with --features local-whisper)"
                }
                LocalModelEngine::Parakeet => {
                    "local Parakeet support is disabled (compile with --features local-parakeet)"
                }
            }));
        }
        let models_root = self.models_root()?;
        if !is_spec_downloaded(&models_root, &spec) {
            return Err(EarError::Model(format!(
                "local model '{}' is not downloaded; download it in Local Models first",
                spec.id
            )));
        }
        let load_path = model_load_path(&models_root, &spec)?;
        let loader = Arc::clone(&self.loader);
        let mut slot_guard = self.loaded.clone().lock_owned().await;

        tokio::task::spawn_blocking(move || {
            let needs_load = slot_guard
                .as_ref()
                .map(|slot| slot.model_id != spec.id)
                .unwrap_or(true);
            if needs_load {
                // Drop any previously loaded model before allocating the next one.
                *slot_guard = None;
                let engine_instance = loader.load(&spec, &load_path)?;
                *slot_guard = Some(LoadedSlot {
                    model_id: spec.id.clone(),
                    last_used: Instant::now(),
                    engine: engine_instance,
                });
            }
            let slot = slot_guard
                .as_mut()
                .expect("slot was just populated when missing");
            slot.last_used = Instant::now();
            let text = slot.engine.transcribe(&samples, &params)?;
            slot.last_used = Instant::now();
            Ok(text)
        })
        .await
        .map_err(|error| EarError::Stt(format!("local inference task failed: {error}")))?
    }

    pub fn start_download(
        self: &Arc<Self>,
        model_id: &str,
        sink: Arc<dyn ModelDownloadSink>,
    ) -> EarResult<()> {
        validate_model_id(model_id)?;
        let spec = self
            .catalog
            .iter()
            .find(|entry| entry.id == model_id)
            .cloned()
            .ok_or_else(|| EarError::Model(format!("unknown local model '{model_id}'")))?;
        let models_root = self.models_root()?;
        let control = Arc::new(DownloadControl::default());

        {
            let mut active = self
                .downloads
                .lock()
                .map_err(|_| EarError::Model("download registry lock is poisoned".to_string()))?;
            if active.contains_key(model_id) {
                return Err(EarError::Model(format!(
                    "model '{model_id}' is already downloading"
                )));
            }
            active.insert(model_id.to_string(), Arc::clone(&control));
        }

        let downloads = Arc::clone(&self.downloads);
        let id = model_id.to_string();
        tokio::spawn(async move {
            let result = download_model_spec(&spec, &models_root, &control, sink.as_ref()).await;
            if let Err(error) = result {
                tracing::debug!(model_id = %id, %error, "local model download ended without completion");
            }
            if let Ok(mut active) = downloads.lock() {
                active.remove(&id);
            }
        });
        Ok(())
    }

    pub fn cancel_download(&self, model_id: &str) -> EarResult<bool> {
        let active = self
            .downloads
            .lock()
            .map_err(|_| EarError::Model("download registry lock is poisoned".to_string()))?;
        if let Some(control) = active.get(model_id) {
            control.cancel();
            Ok(true)
        } else {
            Ok(false)
        }
    }

    pub async fn delete_model(&self, model_id: &str) -> EarResult<()> {
        validate_model_id(model_id)?;
        let spec = self
            .catalog
            .iter()
            .find(|entry| entry.id == model_id)
            .cloned()
            .ok_or_else(|| EarError::Model(format!("unknown local model '{model_id}'")))?;
        let _ = self.cancel_download(model_id)?;
        {
            let mut slot = self.loaded.lock().await;
            if slot
                .as_ref()
                .is_some_and(|loaded| loaded.model_id == model_id)
            {
                *slot = None;
            }
        }
        let models_root = self.models_root()?;
        delete_model_artifacts(&spec, &models_root)
    }

    pub async fn unload_now(&self) -> bool {
        self.loaded.lock().await.take().is_some()
    }

    pub fn unload_if_idle(&self, idle_timeout: Duration, now: Instant) -> bool {
        let Ok(mut guard) = self.loaded.try_lock() else {
            return false;
        };
        let should_unload = guard
            .as_ref()
            .is_some_and(|slot| now.saturating_duration_since(slot.last_used) >= idle_timeout);
        if should_unload {
            *guard = None;
            true
        } else {
            false
        }
    }

    pub fn start_idle_reaper(self: &Arc<Self>, check_interval: Duration) {
        let manager = Arc::downgrade(self);
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(check_interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                ticker.tick().await;
                let Some(manager) = manager.upgrade() else {
                    break;
                };
                let Ok(settings) = manager.config.load_settings() else {
                    continue;
                };
                if settings.model_idle_unload_minutes == 0 {
                    continue;
                }
                let timeout =
                    Duration::from_secs(u64::from(settings.model_idle_unload_minutes) * 60);
                if manager.unload_if_idle(timeout, Instant::now()) {
                    tracing::info!("unloaded idle local STT model to free memory");
                }
            }
        });
    }

    fn find_spec(&self, engine: LocalModelEngine, model_id: &str) -> EarResult<&LocalModelSpec> {
        let spec = self
            .catalog
            .iter()
            .find(|entry| entry.id == model_id)
            .ok_or_else(|| EarError::Model(format!("unknown local model '{model_id}'")))?;
        if spec.engine != engine {
            return Err(EarError::Config(format!(
                "model '{}' belongs to {:?}, not {:?}",
                model_id, spec.engine, engine
            )));
        }
        Ok(spec)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;
    use crate::{
        models::catalog::{artifact_target_path, ModelArtifact},
        storage::JsonConfigStore,
    };

    struct MockLoader {
        loads: Arc<AtomicUsize>,
        drops: Arc<AtomicUsize>,
    }

    struct MockEngine {
        id: String,
        drops: Arc<AtomicUsize>,
    }

    impl Drop for MockEngine {
        fn drop(&mut self) {
            self.drops.fetch_add(1, Ordering::AcqRel);
        }
    }

    impl LoadedSpeechEngine for MockEngine {
        fn transcribe(
            &mut self,
            samples: &[f32],
            params: &LocalTranscribeParams,
        ) -> EarResult<String> {
            Ok(format!(
                "{}:{}:{}:{}",
                self.id,
                samples.len(),
                params.language.as_deref().unwrap_or("auto"),
                params.translate_to_english
            ))
        }
    }

    impl ModelEngineLoader for MockLoader {
        fn is_engine_compiled(&self, _engine: LocalModelEngine) -> bool {
            true
        }

        fn accelerator_label(&self, _engine: LocalModelEngine) -> String {
            "MockCPU".to_string()
        }

        fn load(
            &self,
            spec: &LocalModelSpec,
            _path: &Path,
        ) -> EarResult<Box<dyn LoadedSpeechEngine>> {
            self.loads.fetch_add(1, Ordering::AcqRel);
            Ok(Box::new(MockEngine {
                id: spec.id.clone(),
                drops: Arc::clone(&self.drops),
            }))
        }
    }

    fn test_catalog() -> Vec<LocalModelSpec> {
        vec![
            LocalModelSpec {
                id: "whisper-tiny".to_string(),
                display_name: "Whisper Tiny".to_string(),
                engine: LocalModelEngine::Whisper,
                quantization: "F16".to_string(),
                disk_size_mb: 75,
                estimated_ram_mb: 250,
                languages: "100+ languages".to_string(),
                artifacts: vec![ModelArtifact {
                    relative_path: "ggml-tiny.bin".to_string(),
                    url: "http://127.0.0.1/tiny.bin".to_string(),
                    size_bytes: 5,
                    sha256: String::new(),
                }],
            },
            LocalModelSpec {
                id: "parakeet-tdt-0.6b-v2-int8".to_string(),
                display_name: "Parakeet v2".to_string(),
                engine: LocalModelEngine::Parakeet,
                quantization: "Int8".to_string(),
                disk_size_mb: 661,
                estimated_ram_mb: 1100,
                languages: "English".to_string(),
                artifacts: vec![ModelArtifact {
                    relative_path: "vocab.txt".to_string(),
                    url: "http://127.0.0.1/vocab.txt".to_string(),
                    size_bytes: 5,
                    sha256: String::new(),
                }],
            },
        ]
    }

    fn seed_downloaded(root: &Path, spec: &LocalModelSpec) {
        for artifact in &spec.artifacts {
            let path = artifact_target_path(root, spec, artifact).expect("artifact path");
            std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
            std::fs::write(&path, b"12345").expect("write weight");
        }
    }

    #[tokio::test]
    async fn keeps_active_model_warm_and_unloads_on_idle_manual_and_delete() {
        let dir = tempfile::tempdir().expect("tempdir");
        let config = Arc::new(JsonConfigStore::new(dir.path()).expect("config"));
        let default_models = dir.path().join("models");
        let catalog = test_catalog();
        seed_downloaded(&default_models, &catalog[0]);
        seed_downloaded(&default_models, &catalog[1]);

        let loads = Arc::new(AtomicUsize::new(0));
        let drops = Arc::new(AtomicUsize::new(0));
        let manager = ModelManager::new_with_loader(
            config,
            default_models,
            catalog,
            Arc::new(MockLoader {
                loads: Arc::clone(&loads),
                drops: Arc::clone(&drops),
            }),
        );

        let first = manager
            .transcribe(
                LocalModelEngine::Whisper,
                "whisper-tiny",
                vec![0.0; 160],
                LocalTranscribeParams::default(),
            )
            .await
            .expect("first transcribe");
        assert_eq!(first, "whisper-tiny:160:auto:false");
        let second = manager
            .transcribe(
                LocalModelEngine::Whisper,
                "whisper-tiny",
                vec![0.0; 320],
                LocalTranscribeParams {
                    language: Some("en".to_string()),
                    translate_to_english: true,
                    vocabulary_hints: Vec::new(),
                },
            )
            .await
            .expect("second warm transcribe");
        assert_eq!(second, "whisper-tiny:320:en:true");
        assert_eq!(loads.load(Ordering::Acquire), 1);
        assert_eq!(drops.load(Ordering::Acquire), 0);

        let models = manager.list_models().await.expect("list");
        assert!(
            models
                .iter()
                .find(|m| m.id == "whisper-tiny")
                .unwrap()
                .loaded
        );

        assert!(!manager.unload_if_idle(Duration::from_secs(600), Instant::now()));
        assert!(manager.unload_if_idle(
            Duration::from_secs(600),
            Instant::now() + Duration::from_secs(601)
        ));
        assert_eq!(drops.load(Ordering::Acquire), 1);

        // Switching engines loads Parakeet, and delete_model unloads before removing files.
        manager
            .transcribe(
                LocalModelEngine::Parakeet,
                "parakeet-tdt-0.6b-v2-int8",
                vec![0.0; 80],
                LocalTranscribeParams::default(),
            )
            .await
            .expect("parakeet transcribe");
        assert_eq!(loads.load(Ordering::Acquire), 2);
        manager
            .delete_model("parakeet-tdt-0.6b-v2-int8")
            .await
            .expect("delete");
        assert_eq!(drops.load(Ordering::Acquire), 2);
        let after_delete = manager.list_models().await.expect("list after delete");
        let parakeet = after_delete
            .iter()
            .find(|m| m.id == "parakeet-tdt-0.6b-v2-int8")
            .unwrap();
        assert!(!parakeet.downloaded);
        assert!(!parakeet.loaded);
    }

    #[tokio::test]
    async fn custom_models_dir_override_is_respected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let custom_dir = tempfile::tempdir().expect("custom");
        let config = Arc::new(JsonConfigStore::new(dir.path()).expect("config"));
        let mut settings = config.load_settings().expect("settings");
        settings.models_dir = Some(custom_dir.path().to_string_lossy().into_owned());
        config.save_settings(&settings).expect("save settings");

        let catalog = test_catalog();
        seed_downloaded(custom_dir.path(), &catalog[0]);

        let manager = ModelManager::new_with_loader(
            config,
            dir.path().join("models"),
            catalog,
            Arc::new(MockLoader {
                loads: Arc::new(AtomicUsize::new(0)),
                drops: Arc::new(AtomicUsize::new(0)),
            }),
        );
        let models = manager.list_models().await.expect("list");
        assert!(
            models
                .iter()
                .find(|m| m.id == "whisper-tiny")
                .unwrap()
                .downloaded
        );
        assert!(!manager.unload_now().await);
    }
}
