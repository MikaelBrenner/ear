use std::time::Instant;

use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    domain::{AppSettings, PermissionKind, PermissionsStatus, PipelineStateEvent},
    error::EarError,
    platform::{overlay::NativeOverlayController, OverlayController},
    AppState,
};

pub(crate) fn emit_pipeline_state(app: &AppHandle, payload: &PipelineStateEvent) {
    if let Err(error) = app.emit("ear://pipeline-state", payload) {
        tracing::debug!(%error, "failed to emit pipeline state");
    }
}

#[tauri::command]
pub async fn set_active_mode(
    mode_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PipelineStateEvent, String> {
    let modes = state.config.list_modes().map_err(ipc_error)?;
    let mode = modes
        .into_iter()
        .find(|mode| mode.id == mode_id)
        .ok_or_else(|| format!("Mode '{mode_id}' does not exist"))?;
    let mut settings = state.config.load_settings().map_err(ipc_error)?;
    settings.active_mode_id = mode.id.clone();
    state.config.save_settings(&settings).map_err(ipc_error)?;

    let mut pipeline = state.pipeline.write().await;
    pipeline.set_active_mode(mode.id, mode.name);
    let snapshot = pipeline.snapshot();
    drop(pipeline);
    emit_pipeline_state(&app, &snapshot);
    Ok(snapshot)
}

/// W3 owns the presentation transition; W4 attaches audio/STT/LLM side effects.
#[tauri::command]
pub async fn stop_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PipelineStateEvent, String> {
    let mut pipeline = state.pipeline.write().await;
    pipeline.stop_recording().map_err(ipc_error)?;
    let snapshot = pipeline.snapshot();
    drop(pipeline);
    emit_pipeline_state(&app, &snapshot);
    Ok(snapshot)
}

/// W3 owns cancel confirmation; W4 adds audio discard and pending-record cleanup.
#[tauri::command]
pub async fn cancel_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PipelineStateEvent, String> {
    let mut pipeline = state.pipeline.write().await;
    let _ = pipeline.cancel_recording(Instant::now());
    let snapshot = pipeline.snapshot();
    drop(pipeline);
    emit_pipeline_state(&app, &snapshot);
    Ok(snapshot)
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
