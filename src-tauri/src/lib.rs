pub mod audio;
pub mod commands;
pub mod domain;
pub mod error;
pub mod http;
pub mod llm;
pub mod models;
pub mod pipeline;
pub mod platform;
pub mod postprocess;
pub mod providers;
pub mod storage;
pub mod stt;
#[cfg(test)]
pub mod test_support;

use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use audio::{
    AudioCaptureEngine, CpalAudioEngine, NullAudioEventSink, RodioCuePlayer, SharedAudioEventSink,
    SoundCuePlayer,
};
use commands::{
    audio::TauriAudioEventSink,
    dictation::{set_active_mode_impl, TauriHotkeyActionSink},
};
use domain::DictationRecord;
use error::EarResult;
use models::ModelManager;
use pipeline::PipelineOrchestrator;
use platform::{
    overlay::NativeOverlayController, ContextReader, HotkeyManager, KeyringSecretStore,
    OverlayController, PasteService, PermissionChecker, SecretStore,
};
use storage::{ConfigStore, HistoryStore, JsonConfigStore, SqliteHistoryStore};
use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Emitter, Manager, WindowEvent,
};
use tokio::sync::RwLock;

const MAIN_WINDOW_LABEL: &str = "main";
const HUD_WINDOW_LABEL: &str = "hud";
const TRAY_OPEN_ID: &str = "open-ear";
const TRAY_HISTORY_ID: &str = "open-history";
const TRAY_PAUSE_HOTKEYS_ID: &str = "pause-hotkeys";
const TRAY_TOGGLE_HUD_ID: &str = "toggle-hud-preview";
const TRAY_QUIT_ID: &str = "quit-ear";
const TRAY_MODE_PREFIX: &str = "tray-mode:";

/// Shared application state managed by Tauri.
pub struct AppState {
    pub pipeline: Arc<RwLock<PipelineOrchestrator>>,
    pub history: Arc<dyn HistoryStore>,
    pub config: Arc<dyn ConfigStore>,
    pub secrets: Arc<dyn SecretStore>,
    pub audio: Arc<dyn AudioCaptureEngine>,
    pub sound_cues: Arc<dyn SoundCuePlayer>,
    pub hotkeys: Arc<dyn HotkeyManager>,
    pub hotkeys_paused: Arc<AtomicBool>,
    pub context: Arc<dyn ContextReader>,
    pub paste: Arc<dyn PasteService>,
    pub permissions: Arc<dyn PermissionChecker>,
    pub models: Arc<ModelManager>,
    pub data_dir: PathBuf,
    pub last_transcript: Arc<Mutex<Option<DictationRecord>>>,
}

impl AppState {
    pub fn new(data_dir: impl AsRef<Path>) -> EarResult<Self> {
        Self::new_with_audio_events(data_dir, Arc::new(NullAudioEventSink))
    }

    fn new_with_audio_events(
        data_dir: impl AsRef<Path>,
        audio_events: SharedAudioEventSink,
    ) -> EarResult<Self> {
        let data_dir = data_dir.as_ref();
        let config: Arc<dyn ConfigStore> = Arc::new(JsonConfigStore::new(data_dir.to_path_buf())?);
        let models = Arc::new(ModelManager::new(
            Arc::clone(&config),
            data_dir.join("models"),
        ));
        Ok(Self {
            pipeline: Arc::new(RwLock::new(PipelineOrchestrator::new())),
            history: Arc::new(SqliteHistoryStore::open(data_dir.join("history.sqlite"))?),
            config,
            secrets: Arc::new(KeyringSecretStore::new()),
            audio: Arc::new(CpalAudioEngine::new(audio_events)),
            sound_cues: Arc::new(RodioCuePlayer::new()),
            hotkeys: platform::native_hotkey_manager(),
            hotkeys_paused: Arc::new(AtomicBool::new(false)),
            context: platform::native_context_reader(),
            paste: platform::native_paste_service(),
            permissions: platform::native_permission_checker(),
            models,
            data_dir: data_dir.to_path_buf(),
            last_transcript: Arc::new(Mutex::new(None)),
        })
    }

    fn initialize(audio_events: SharedAudioEventSink) -> EarResult<Self> {
        Self::new_with_audio_events(storage::default_data_dir()?, audio_events)
    }
}

fn show_main_window(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window(MAIN_WINDOW_LABEL)
        .ok_or_else(|| "Main window is unavailable".to_string())?;
    window.show().map_err(|error| error.to_string())?;
    window.unminimize().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())
}

pub(crate) fn toggle_hud_visibility(app: &AppHandle) -> Result<bool, String> {
    let overlay = app
        .try_state::<NativeOverlayController>()
        .ok_or_else(|| "HUD controller is unavailable".to_string())?;
    let visible = overlay.is_visible().map_err(|error| error.to_string())?;
    if visible {
        overlay.hide().map_err(|error| error.to_string())?;
    } else {
        overlay.show().map_err(|error| error.to_string())?;
    }
    Ok(!visible)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ear_lib=info".into()),
        )
        .try_init();

    #[cfg(target_os = "macos")]
    let builder = tauri::Builder::default().plugin(tauri_nspanel::init());
    #[cfg(not(target_os = "macos"))]
    let builder = tauri::Builder::default();

    builder
        .setup(|app| {
            let audio_events = Arc::new(TauriAudioEventSink::new(app.handle().clone()));
            let app_state = AppState::initialize(audio_events)?;
            let settings = app_state.config.load_settings()?;
            let selected_mic_id = settings.selected_mic_id;
            let hud_mini_mode = settings.hud.mini_mode;
            let hud_positions = settings.hud.positions.clone();
            let hotkey_config = settings.hotkeys.clone();
            let hotkey_manager = app_state.hotkeys.clone();
            let config_store = app_state.config.clone();
            // Keep an in-memory pre-roll armed for fast recording starts. Failure
            // (for example, no attached mic) must not prevent the shell opening.
            // Checking TCC status first also avoids an unsolicited macOS prompt.
            let microphone_granted = app_state
                .permissions
                .status()
                .map(|status| status.microphone_granted)
                .unwrap_or(false);
            if microphone_granted {
                if let Err(error) = app_state.audio.arm(selected_mic_id.as_deref()) {
                    tracing::warn!(%error, "microphone pre-roll is not armed");
                }
            }
            app_state.models.start_idle_reaper(Duration::from_secs(15));
            app.manage(app_state);

            let open_item = MenuItem::with_id(app, TRAY_OPEN_ID, "Open Ear", true, None::<&str>)?;
            let history_item = MenuItem::with_id(
                app,
                TRAY_HISTORY_ID,
                "History & Telemetry",
                true,
                None::<&str>,
            )?;

            let modes = config_store.list_modes().unwrap_or_default();
            let active_mode_id = settings.active_mode_id.clone();
            let mut mode_items = Vec::new();
            for mode in modes.into_iter().take(12) {
                let item = CheckMenuItem::with_id(
                    app,
                    format!("{TRAY_MODE_PREFIX}{}", mode.id),
                    &mode.name,
                    true,
                    mode.id == active_mode_id,
                    None::<&str>,
                )?;
                mode_items.push(item);
            }
            let mode_item_refs: Vec<&dyn tauri::menu::IsMenuItem<tauri::Wry>> = mode_items
                .iter()
                .map(|item| item as &dyn tauri::menu::IsMenuItem<tauri::Wry>)
                .collect();
            let mode_submenu = Submenu::with_id_and_items(
                app,
                "tray-modes",
                "Active Mode",
                true,
                &mode_item_refs,
            )?;

            let pause_hotkeys_item = CheckMenuItem::with_id(
                app,
                TRAY_PAUSE_HOTKEYS_ID,
                "Pause Global Hotkeys",
                true,
                false,
                None::<&str>,
            )?;
            let toggle_hud_item = MenuItem::with_id(
                app,
                TRAY_TOGGLE_HUD_ID,
                "Toggle HUD Preview",
                true,
                None::<&str>,
            )?;
            let separator = PredefinedMenuItem::separator(app)?;
            let quit_item = MenuItem::with_id(app, TRAY_QUIT_ID, "Quit", true, None::<&str>)?;
            let menu = Menu::with_items(
                app,
                &[
                    &open_item,
                    &history_item,
                    &mode_submenu,
                    &pause_hotkeys_item,
                    &toggle_hud_item,
                    &separator,
                    &quit_item,
                ],
            )?;

            let tray_mode_items = mode_items.clone();
            let tray_pause_item = pause_hotkeys_item.clone();

            TrayIconBuilder::new()
                .icon(
                    app.default_window_icon()
                        .ok_or("Ear tray icon is unavailable")?
                        .clone(),
                )
                .tooltip("Ear")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(move |app, event| {
                    let event_id = event.id.as_ref();
                    if event_id == TRAY_OPEN_ID {
                        if let Err(error) = show_main_window(app) {
                            tracing::error!(%error, "failed to open the Main window");
                        }
                    } else if event_id == TRAY_HISTORY_ID {
                        if let Err(error) = show_main_window(app) {
                            tracing::error!(%error, "failed to open Main window for History");
                        }
                        let _ = app.emit("ear://navigate", "history");
                    } else if event_id == TRAY_PAUSE_HOTKEYS_ID {
                        if let Some(state) = app.try_state::<AppState>() {
                            let paused = !state.hotkeys_paused.load(Ordering::Acquire);
                            let result = if paused {
                                state.hotkeys.stop()
                            } else {
                                state.config.load_settings().and_then(|cfg| {
                                    state.hotkeys.start(
                                        &cfg.hotkeys,
                                        Arc::new(TauriHotkeyActionSink::new(app.clone())),
                                    )
                                })
                            };
                            match result {
                                Ok(()) => {
                                    state.hotkeys_paused.store(paused, Ordering::Release);
                                    let _ = tray_pause_item.set_checked(paused);
                                }
                                Err(error) => {
                                    tracing::error!(%error, "failed to toggle hotkeys pause state");
                                }
                            }
                        }
                    } else if event_id == TRAY_TOGGLE_HUD_ID {
                        if let Err(error) = toggle_hud_visibility(app) {
                            tracing::error!(%error, "failed to toggle the HUD preview");
                        }
                    } else if event_id == TRAY_QUIT_ID {
                        if let Some(state) = app.try_state::<AppState>() {
                            let _ = state.hotkeys.stop();
                        }
                        app.exit(0);
                    } else if let Some(mode_id) = event_id.strip_prefix(TRAY_MODE_PREFIX) {
                        for item in &tray_mode_items {
                            let _ = item.set_checked(item.id().as_ref() == event_id);
                        }
                        let app_handle = app.clone();
                        let mode_id = mode_id.to_string();
                        tauri::async_runtime::spawn(async move {
                            if let Err(error) = set_active_mode_impl(&app_handle, &mode_id).await {
                                tracing::warn!(%error, "failed to switch active mode from tray");
                            }
                        });
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Err(error) = show_main_window(tray.app_handle()) {
                            tracing::error!(%error, "failed to open the Main window from the tray");
                        }
                    }
                })
                .build(app)?;

            let hud = app
                .get_webview_window(HUD_WINDOW_LABEL)
                .ok_or("HUD window was not created")?;
            let overlay = NativeOverlayController::new(
                hud.clone(),
                hud_mini_mode,
                hud_positions,
                config_store,
            )?;
            app.manage(overlay);
            let hotkey_sink = Arc::new(TauriHotkeyActionSink::new(app.handle().clone()));
            if let Err(error) = hotkey_manager.start(&hotkey_config, hotkey_sink) {
                tracing::warn!(%error, "global hotkeys are not active");
            }
            if let Some(app_state) = app.try_state::<AppState>() {
                if let Err(error) = commands::history::enforce_retention_for_stores(
                    app_state.config.as_ref(),
                    app_state.history.as_ref(),
                    &app_state.data_dir,
                ) {
                    tracing::warn!(%error, "failed to enforce startup retention policy");
                }
            }
            if hud.is_visible()? {
                hud.hide()?;
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == MAIN_WINDOW_LABEL {
                if let WindowEvent::CloseRequested { api, .. } = event {
                    api.prevent_close();
                    if let Err(error) = window.hide() {
                        tracing::error!(%error, "failed to hide the Main window");
                    }
                }
            } else if window.label() == HUD_WINDOW_LABEL
                && matches!(
                    event,
                    WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. }
                )
            {
                if let Some(overlay) = window.app_handle().try_state::<NativeOverlayController>() {
                    if let Err(error) = overlay.remember_current_position() {
                        tracing::debug!(%error, "failed to remember HUD monitor position");
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::health_check,
            commands::get_pipeline_state,
            commands::toggle_hud_preview,
            commands::audio::list_audio_devices,
            commands::audio::test_sound_cue,
            commands::platform::set_active_mode,
            commands::dictation::start_recording,
            commands::dictation::stop_recording,
            commands::dictation::cancel_recording,
            commands::dictation::paste_last_transcription,
            commands::platform::set_hud_mini_mode,
            commands::platform::get_permissions_status,
            commands::platform::request_permission,
            commands::platform::list_running_apps,
            commands::providers::test_provider_connection,
            commands::providers::discover_ollama_models,
            commands::models::list_local_models,
            commands::models::download_local_model,
            commands::models::cancel_model_download,
            commands::models::delete_local_model,
            commands::models::unload_loaded_models,
            commands::storage::get_settings,
            commands::storage::update_settings,
            commands::storage::get_data_paths,
            commands::storage::export_portable_backup,
            commands::storage::import_portable_backup,
            commands::storage::list_modes,
            commands::storage::save_mode,
            commands::storage::delete_mode,
            commands::storage::export_mode_json,
            commands::storage::import_mode_json,
            commands::storage::list_providers,
            commands::storage::save_provider,
            commands::storage::set_provider_api_key,
            commands::storage::delete_provider_api_key,
            commands::storage::has_provider_api_key,
            commands::storage::list_vocabulary,
            commands::storage::save_vocabulary,
            commands::storage::list_replacements,
            commands::storage::save_replacements,
            commands::storage::preview_replacements,
            commands::history::query_history,
            commands::history::get_dictation,
            commands::history::reprocess_dictation,
            commands::history::delete_dictation,
            commands::history::clear_history,
            commands::history::purge_audio_files_only,
            commands::history::run_retention_purge,
            commands::history::get_usage_summary,
            commands::history::read_audio_base64,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ear application");
}
