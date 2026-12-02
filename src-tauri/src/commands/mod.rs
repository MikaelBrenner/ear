pub mod audio;
pub mod dictation;
pub mod history;
pub mod models;
pub mod platform;
pub mod providers;
pub mod storage;

use tauri::{AppHandle, State};

use crate::domain::{HealthCheckResponse, PipelineStateEvent};
use crate::AppState;

#[allow(clippy::vec_init_then_push)]
fn collect_enabled_features() -> Vec<String> {
    #[allow(unused_mut)]
    let mut features = Vec::new();
    #[cfg(feature = "local-whisper")]
    features.push("local-whisper".to_string());
    #[cfg(feature = "local-parakeet")]
    features.push("local-parakeet".to_string());
    #[cfg(feature = "gpu-vulkan")]
    features.push("gpu-vulkan".to_string());
    #[cfg(feature = "gpu-metal")]
    features.push("gpu-metal".to_string());
    #[cfg(feature = "gpu-directml")]
    features.push("gpu-directml".to_string());
    #[cfg(feature = "gpu-coreml")]
    features.push("gpu-coreml".to_string());
    features
}

#[tauri::command]
pub async fn health_check() -> HealthCheckResponse {
    HealthCheckResponse {
        app_name: "Ear".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        platform: std::env::consts::OS.to_string(),
        arch: std::env::consts::ARCH.to_string(),
        enabled_features: collect_enabled_features(),
        runtime: "tauri".to_string(),
    }
}

#[tauri::command]
pub async fn get_pipeline_state(state: State<'_, AppState>) -> Result<PipelineStateEvent, String> {
    let orchestrator = state.pipeline.read().await;
    Ok(orchestrator.snapshot())
}

/// Shows or hides the existing HUD window without focusing it.
#[tauri::command]
pub fn toggle_hud_preview(app: AppHandle) -> Result<bool, String> {
    crate::toggle_hud_visibility(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn default_health_check_reports_tauri_and_target() {
        let response = health_check().await;

        assert_eq!(response.app_name, "Ear");
        assert_eq!(response.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(response.runtime, "tauri");
        assert_eq!(response.platform, std::env::consts::OS);
        assert_eq!(response.arch, std::env::consts::ARCH);
        assert_eq!(response.enabled_features, collect_enabled_features());
    }

    #[test]
    fn health_check_uses_camel_case_ipc_fields() {
        let response = HealthCheckResponse {
            app_name: "Ear".to_string(),
            version: "0.1.0".to_string(),
            platform: "test".to_string(),
            arch: "test".to_string(),
            enabled_features: vec!["local-whisper".to_string()],
            runtime: "tauri".to_string(),
        };
        let payload = serde_json::to_value(response).expect("health response should serialize");

        assert!(payload.get("appName").is_some());
        assert!(payload.get("enabledFeatures").is_some());
        assert!(payload.get("app_name").is_none());
        assert!(payload.get("enabled_features").is_none());
    }
}
