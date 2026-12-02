use tauri::{AppHandle, Manager, State};

use crate::{
    domain::{ActivationRule, AppSettings, PermissionKind, PermissionsStatus, PipelineStateEvent},
    error::EarError,
    platform::{overlay::NativeOverlayController, OverlayController},
    AppState,
};

#[tauri::command]
pub async fn set_active_mode(
    mode_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PipelineStateEvent, String> {
    let _ = state;
    crate::commands::dictation::set_active_mode_impl(&app, &mode_id)
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn set_hud_mini_mode(
    mini_mode: bool,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<AppSettings, String> {
    let mut settings = state.config.load_settings().map_err(ipc_error)?;
    settings.hud.mini_mode = mini_mode;
    state.config.save_settings(&settings).map_err(ipc_error)?;
    let overlay = app
        .try_state::<NativeOverlayController>()
        .ok_or_else(|| "HUD controller is unavailable".to_string())?;
    overlay.set_mini_mode(mini_mode).map_err(ipc_error)?;
    Ok(settings)
}

#[tauri::command]
pub fn get_permissions_status(state: State<'_, AppState>) -> Result<PermissionsStatus, String> {
    state.permissions.status().map_err(ipc_error)
}

#[tauri::command]
pub async fn request_permission(
    kind: PermissionKind,
    state: State<'_, AppState>,
) -> Result<PermissionsStatus, String> {
    let permissions = state.permissions.clone();
    let status = tauri::async_runtime::spawn_blocking(move || permissions.request(kind))
        .await
        .map_err(|error| format!("permission request task failed: {error}"))?
        .map_err(ipc_error)?;
    if status.microphone_granted {
        let selected_mic_id = state
            .config
            .load_settings()
            .map_err(ipc_error)?
            .selected_mic_id;
        state
            .audio
            .arm(selected_mic_id.as_deref())
            .map_err(ipc_error)?;
    }
    Ok(status)
}

#[tauri::command]
pub async fn list_running_apps(state: State<'_, AppState>) -> Result<Vec<ActivationRule>, String> {
    let context = state.context.clone();
    tauri::async_runtime::spawn_blocking(move || context.running_apps())
        .await
        .map_err(|error| format!("running apps query failed: {error}"))?
        .map_err(ipc_error)
}

fn ipc_error(error: impl Into<EarError>) -> String {
    error.into().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_payload_uses_camel_case() {
        let payload = serde_json::to_value(PermissionsStatus {
            microphone_granted: true,
            accessibility_granted: false,
        })
        .expect("serialize permissions");
        assert_eq!(payload["microphoneGranted"], true);
        assert_eq!(payload["accessibilityGranted"], false);
        assert!(payload.get("microphone_granted").is_none());
    }
}
