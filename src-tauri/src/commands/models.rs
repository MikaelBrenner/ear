use std::sync::Arc;

use tauri::{AppHandle, Emitter, State};

use crate::{
    domain::{LocalModelInfo, ModelDownloadProgress},
    error::EarError,
    models::downloader::ModelDownloadSink,
    AppState,
};

struct TauriModelDownloadSink {
    app: AppHandle,
}

impl ModelDownloadSink for TauriModelDownloadSink {
    fn emit(&self, progress: ModelDownloadProgress) {
        if let Err(error) = self.app.emit("ear://model-download", &progress) {
            tracing::debug!(%error, "failed to emit model download progress");
        }
    }
}

#[tauri::command]
pub async fn list_local_models(state: State<'_, AppState>) -> Result<Vec<LocalModelInfo>, String> {
    state.models.list_models().await.map_err(ipc_error)
}

#[tauri::command]
pub async fn download_local_model(
    model_id: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let sink = Arc::new(TauriModelDownloadSink { app });
    state
        .models
        .start_download(&model_id, sink)
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn cancel_model_download(
    model_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let _ = state.models.cancel_download(&model_id).map_err(ipc_error)?;
    Ok(())
}

#[tauri::command]
pub async fn delete_local_model(
    model_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state
        .models
        .delete_model(&model_id)
        .await
        .map_err(ipc_error)
}

#[tauri::command]
pub async fn unload_loaded_models(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state.models.unload_now().await)
}

fn ipc_error(error: impl Into<EarError>) -> String {
    error.into().to_string()
}

#[cfg(test)]
mod tests {
    use crate::domain::LocalModelEngine;

    use super::*;

    #[test]
    fn local_model_info_and_download_progress_use_camel_case() {
        let info = serde_json::to_value(LocalModelInfo {
            id: "whisper-tiny".to_string(),
            display_name: "Whisper Tiny".to_string(),
            engine: LocalModelEngine::Whisper,
            quantization: "F16".to_string(),
            disk_size_mb: 75,
            estimated_ram_mb: 250,
            languages: "100+ languages".to_string(),
            downloaded: true,
            loaded: false,
            accelerator: Some("CPU".to_string()),
        })
        .expect("serialize LocalModelInfo");
        assert_eq!(info["displayName"], "Whisper Tiny");
        assert_eq!(info["diskSizeMb"], 75);
        assert_eq!(info["estimatedRamMb"], 250);
        assert!(info.get("display_name").is_none());

        let progress = serde_json::to_value(ModelDownloadProgress {
            model_id: "whisper-tiny".to_string(),
            downloaded_bytes: 512,
            total_bytes: Some(1024),
            status: "downloading".to_string(),
            error: None,
        })
        .expect("serialize ModelDownloadProgress");
        assert_eq!(progress["modelId"], "whisper-tiny");
        assert_eq!(progress["downloadedBytes"], 512);
        assert_eq!(progress["totalBytes"], 1024);
        assert!(progress.get("error").is_none());
    }
}
