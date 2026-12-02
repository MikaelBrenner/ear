use std::sync::{atomic::Ordering, Arc};

use chrono::Utc;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    commands::dictation::TauriHotkeyActionSink,
    domain::{
        AppSettings, DataPathsInfo, Mode, PipelineState, PortableBackup, ProviderConfig,
        ReplacementRule, VocabularyEntry,
    },
    error::{EarError, EarResult},
    platform::{
        hotkeys::HotkeyBindings, overlay::NativeOverlayController, OverlayController, SecretStore,
    },
    storage::ConfigStore,
    AppState,
};

#[tauri::command]
pub fn get_settings(state: State<'_, AppState>) -> Result<AppSettings, String> {
    state.config.load_settings().map_err(ipc_error)
}

#[tauri::command]
pub async fn update_settings(
    settings: AppSettings,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    apply_and_save_settings(settings, &app, &state)
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub fn get_data_paths(state: State<'_, AppState>) -> Result<DataPathsInfo, String> {
    let models_dir = state.models.models_root().map_err(ipc_error)?;
    Ok(DataPathsInfo {
        data_dir: state.data_dir.to_string_lossy().into_owned(),
        models_dir: models_dir.to_string_lossy().into_owned(),
        database_path: state
            .data_dir
            .join("history.sqlite")
            .to_string_lossy()
            .into_owned(),
        audio_dir: state.data_dir.join("audio").to_string_lossy().into_owned(),
    })
}

#[tauri::command]
pub fn export_portable_backup(state: State<'_, AppState>) -> Result<PortableBackup, String> {
    export_portable_backup_with_store(state.config.as_ref()).map_err(ipc_error)
}

#[tauri::command]
pub async fn import_portable_backup(
    backup: PortableBackup,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    if backup.schema_version != 1 {
        return Err(format!(
            "unsupported portable backup schema version {}",
            backup.schema_version
        ));
    }
    HotkeyBindings::from_config(&backup.settings.hotkeys).map_err(ipc_error)?;
    for mode in &backup.modes {
        state.config.save_mode(mode).map_err(ipc_error)?;
    }
    for provider in &backup.providers {
        let mut sanitized = provider.clone();
        sanitized.has_api_key = false;
        state.config.save_provider(&sanitized).map_err(ipc_error)?;
    }
    state
        .config
        .save_vocabulary(&backup.vocabulary)
        .map_err(ipc_error)?;
    state
        .config
        .save_replacements(&backup.replacements)
        .map_err(ipc_error)?;
    apply_and_save_settings(backup.settings, &app, &state)
        .await
        .map_err(ipc_error)
}

async fn apply_and_save_settings(
    mut settings: AppSettings,
    app: &AppHandle,
    state: &AppState,
) -> EarResult<AppSettings> {
    if !settings.sound_cue_volume.is_finite() {
        return Err(EarError::Config(
            "sound cue volume must be finite".to_string(),
        ));
    }
    settings.sound_cue_volume = settings.sound_cue_volume.clamp(0.0, 1.0);
    HotkeyBindings::from_config(&settings.hotkeys)?;

    let previous = state.config.load_settings()?;
    state.config.save_settings(&settings)?;

    if previous.hotkeys != settings.hotkeys && !state.hotkeys_paused.load(Ordering::Acquire) {
        let sink = Arc::new(TauriHotkeyActionSink::new(app.clone()));
        if let Err(error) = state.hotkeys.start(&settings.hotkeys, sink) {
            tracing::warn!(%error, "failed to rebind global hotkeys after settings update");
        }
    }

    if previous.selected_mic_id != settings.selected_mic_id {
        let is_idle = state.pipeline.read().await.snapshot().state == PipelineState::Idle;
        if is_idle {
            if let Err(error) = state.audio.arm(settings.selected_mic_id.as_deref()) {
                tracing::warn!(%error, "failed to arm newly selected microphone");
            }
        }
    }

    if previous.hud.mini_mode != settings.hud.mini_mode {
        if let Some(overlay) = app.try_state::<NativeOverlayController>() {
            let _ = overlay.set_mini_mode(settings.hud.mini_mode);
        }
    }

    if previous.active_mode_id != settings.active_mode_id {
        if let Some(mode) = state
            .config
            .list_modes()?
            .into_iter()
            .find(|item| item.id == settings.active_mode_id)
        {
            let snapshot = {
                let mut pipeline = state.pipeline.write().await;
                pipeline.set_active_mode_definition(&mode);
                pipeline.snapshot()
            };
            let _ = app.emit("ear://pipeline-state", &snapshot);
        }
    }

    if previous.launch_at_login != settings.launch_at_login {
        crate::platform::set_launch_at_login(settings.launch_at_login)?;
    }

    Ok(settings)
}

fn export_portable_backup_with_store(config: &dyn ConfigStore) -> EarResult<PortableBackup> {
    let settings = config.load_settings()?;
    let modes = config.list_modes()?;
    let mut providers = config.list_providers()?;
    for provider in &mut providers {
        provider.has_api_key = false;
    }
    let vocabulary = config.load_vocabulary()?;
    let replacements = config.load_replacements()?;
    Ok(PortableBackup {
        schema_version: 1,
        exported_at: Utc::now().to_rfc3339(),
        settings,
        modes,
        providers,
        vocabulary,
        replacements,
    })
}

#[tauri::command]
pub fn list_modes(state: State<'_, AppState>) -> Result<Vec<Mode>, String> {
    state.config.list_modes().map_err(ipc_error)
}

#[tauri::command]
pub fn save_mode(mode: Mode, state: State<'_, AppState>) -> Result<Mode, String> {
    state.config.save_mode(&mode).map_err(ipc_error)?;
    Ok(mode)
}

#[tauri::command]
pub fn delete_mode(mode_id: String, state: State<'_, AppState>) -> Result<(), String> {
    state.config.delete_mode(&mode_id).map_err(ipc_error)
}

#[tauri::command]
pub fn export_mode_json(mode_id: String, state: State<'_, AppState>) -> Result<String, String> {
    export_mode_json_with_store(state.config.as_ref(), &mode_id).map_err(ipc_error)
}

#[tauri::command]
pub fn import_mode_json(json: String, state: State<'_, AppState>) -> Result<Mode, String> {
    import_mode_json_with_store(state.config.as_ref(), &json).map_err(ipc_error)
}

#[tauri::command]
pub fn list_providers(state: State<'_, AppState>) -> Result<Vec<ProviderConfig>, String> {
    providers_with_status(state.config.as_ref(), state.secrets.as_ref()).map_err(ipc_error)
}

#[tauri::command]
pub fn save_provider(
    provider: ProviderConfig,
    state: State<'_, AppState>,
) -> Result<ProviderConfig, String> {
    state.config.save_provider(&provider).map_err(ipc_error)?;
    let mut persisted = provider;
    persisted.has_api_key = state.secrets.has_secret(&persisted.id).map_err(ipc_error)?;
    Ok(persisted)
}

#[tauri::command]
pub fn set_provider_api_key(
    provider_id: String,
    api_key: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    if api_key.trim().is_empty() {
        return Err("API key must not be empty".to_string());
    }
    state
        .secrets
        .set_secret(&provider_id, &api_key)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn delete_provider_api_key(
    provider_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.secrets.delete_secret(&provider_id).map_err(ipc_error)
}

#[tauri::command]
pub fn has_provider_api_key(
    provider_id: String,
    state: State<'_, AppState>,
) -> Result<bool, String> {
    state.secrets.has_secret(&provider_id).map_err(ipc_error)
}

#[tauri::command]
pub fn list_vocabulary(state: State<'_, AppState>) -> Result<Vec<VocabularyEntry>, String> {
    state.config.load_vocabulary().map_err(ipc_error)
}

#[tauri::command]
pub fn save_vocabulary(
    entries: Vec<VocabularyEntry>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.config.save_vocabulary(&entries).map_err(ipc_error)
}

#[tauri::command]
pub fn list_replacements(state: State<'_, AppState>) -> Result<Vec<ReplacementRule>, String> {
    state.config.load_replacements().map_err(ipc_error)
}

#[tauri::command]
pub fn save_replacements(
    rules: Vec<ReplacementRule>,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.config.save_replacements(&rules).map_err(ipc_error)
}

#[tauri::command]
pub fn preview_replacements(text: String, rules: Vec<ReplacementRule>) -> Result<String, String> {
    crate::postprocess::apply_replacements(&text, &rules).map_err(ipc_error)
}

fn export_mode_json_with_store(config: &dyn ConfigStore, mode_id: &str) -> EarResult<String> {
    let mode = config
        .list_modes()?
        .into_iter()
        .find(|mode| mode.id == mode_id)
        .ok_or_else(|| EarError::Config(format!("Mode '{mode_id}' does not exist")))?;
    serde_json::to_string_pretty(&mode).map_err(EarError::from)
}

fn import_mode_json_with_store(config: &dyn ConfigStore, json: &str) -> EarResult<Mode> {
    let mut mode: Mode = serde_json::from_str(json)?;
    if mode.name.trim().is_empty() {
        mode.name = "Imported Mode".to_string();
    } else {
        mode.name = mode.name.trim().to_string();
    }
    mode.built_in = false;
    let existing = config.list_modes()?;
    let base_slug = sanitize_slug(if mode.id.trim().is_empty() {
        &mode.name
    } else {
        &mode.id
    });
    mode.id = unique_mode_id(&base_slug, &existing);
    config.save_mode(&mode)?;
    Ok(mode)
}

fn sanitize_slug(input: &str) -> String {
    let mut slug = String::new();
    let mut last_dash = false;
    for byte in input.trim().to_ascii_lowercase().bytes() {
        if byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_' {
            slug.push(byte as char);
            last_dash = false;
        } else if !last_dash && !slug.is_empty() {
            slug.push('-');
            last_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-').chars().take(120).collect::<String>();
    if trimmed.is_empty() {
        "imported-mode".to_string()
    } else {
        trimmed
    }
}

fn unique_mode_id(base: &str, existing: &[Mode]) -> String {
    if !existing.iter().any(|mode| mode.id == base) {
        return base.to_string();
    }
    let imported = format!("{base}-imported");
    if !existing.iter().any(|mode| mode.id == imported) {
        return imported;
    }
    let mut index = 2_u32;
    loop {
        let candidate = format!("{imported}-{index}");
        if !existing.iter().any(|mode| mode.id == candidate) {
            return candidate;
        }
        index += 1;
    }
}

fn providers_with_status(
    config: &dyn ConfigStore,
    secrets: &dyn SecretStore,
) -> EarResult<Vec<ProviderConfig>> {
    let mut providers = config.list_providers()?;
    for provider in &mut providers {
        provider.has_api_key = secrets.has_secret(&provider.id)?;
    }
    Ok(providers)
}

fn ipc_error(error: EarError) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Mutex};

    use crate::{
        domain::{ProviderCapability, ProviderKind},
        storage::JsonConfigStore,
    };

    use super::*;

    #[derive(Default)]
    struct MockSecrets {
        values: Mutex<HashMap<String, String>>,
    }

    impl SecretStore for MockSecrets {
        fn set_secret(&self, key: &str, value: &str) -> EarResult<()> {
            self.values
                .lock()
                .expect("mock secrets")
                .insert(key.to_string(), value.to_string());
            Ok(())
        }

        fn get_secret(&self, key: &str) -> EarResult<Option<String>> {
            Ok(self.values.lock().expect("mock secrets").get(key).cloned())
        }

        fn delete_secret(&self, key: &str) -> EarResult<()> {
            self.values.lock().expect("mock secrets").remove(key);
            Ok(())
        }

        fn has_secret(&self, key: &str) -> EarResult<bool> {
            Ok(self.values.lock().expect("mock secrets").contains_key(key))
        }
    }

    #[test]
    fn provider_ipc_contains_presence_but_never_key_material() {
        let directory = tempfile::TempDir::new().expect("temp directory");
        let config = JsonConfigStore::new(directory.path()).expect("config store");
        let secrets = MockSecrets::default();
        let provider = ProviderConfig {
            id: "openai".to_string(),
            display_name: "OpenAI".to_string(),
            kind: ProviderKind::Openai,
            capabilities: vec![ProviderCapability::Stt, ProviderCapability::Llm],
            base_url: None,
            default_model: None,
            requires_api_key: true,
            has_api_key: false,
        };
        config.save_provider(&provider).expect("save provider");
        secrets
            .set_secret("openai", "disposable-secret-value")
            .expect("set mock secret");

        let providers = providers_with_status(&config, &secrets).expect("provider status");
        assert!(providers[0].has_api_key);
        let payload = serde_json::to_string(&providers).expect("serialize providers");
        assert!(payload.contains("\"hasApiKey\":true"));
        assert!(!payload.contains("disposable-secret-value"));
        assert!(!payload.contains("apiKey"));
        let persisted = std::fs::read_to_string(directory.path().join("providers.json"))
            .expect("provider JSON");
        assert!(!persisted.contains("disposable-secret-value"));
    }

    #[test]
    fn mode_json_export_and_import_generate_safe_non_colliding_custom_modes() {
        let directory = tempfile::TempDir::new().expect("temp directory");
        let config = JsonConfigStore::new(directory.path()).expect("config store");
        let exported = export_mode_json_with_store(&config, "email").expect("export email");
        let imported = import_mode_json_with_store(&config, &exported).expect("import copy");
        assert_eq!(imported.id, "email-imported");
        assert!(!imported.built_in);
        let second = import_mode_json_with_store(&config, &exported).expect("second import");
        assert_eq!(second.id, "email-imported-2");
    }

    #[test]
    fn preview_replacements_validates_regex_and_applies_rules() {
        let output = preview_replacements(
            "hello ear".to_string(),
            vec![ReplacementRule {
                id: "r1".to_string(),
                pattern: "ear".to_string(),
                replacement: "Ear".to_string(),
                is_regex: false,
                case_sensitive: false,
                whole_word: true,
                enabled: true,
            }],
        )
        .expect("preview");
        assert_eq!(output, "hello Ear");
        assert!(preview_replacements(
            "hello".to_string(),
            vec![ReplacementRule {
                id: "bad".to_string(),
                pattern: "(".to_string(),
                replacement: "x".to_string(),
                is_regex: true,
                case_sensitive: false,
                whole_word: false,
                enabled: true,
            }],
        )
        .is_err());
    }

    #[test]
    fn portable_backup_exports_config_without_any_api_key_material() {
        let directory = tempfile::TempDir::new().expect("temp directory");
        let config = JsonConfigStore::new(directory.path()).expect("config store");
        config
            .save_provider(&ProviderConfig {
                id: "openai".to_string(),
                display_name: "OpenAI".to_string(),
                kind: ProviderKind::Openai,
                capabilities: vec![ProviderCapability::Stt, ProviderCapability::Llm],
                base_url: None,
                default_model: Some("gpt-4.1-mini".to_string()),
                requires_api_key: true,
                has_api_key: true,
            })
            .expect("save provider");
        let backup = export_portable_backup_with_store(&config).expect("export portable backup");
        assert_eq!(backup.schema_version, 1);
        assert!(backup
            .providers
            .iter()
            .all(|provider| !provider.has_api_key));
        let json = serde_json::to_string(&backup).expect("serialize backup");
        assert!(!json.contains("apiKey"));
    }
}
