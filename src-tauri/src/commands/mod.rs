use tauri::State;

use crate::domain::{HealthCheckResponse, PipelineStateEvent};
use crate::AppState;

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
