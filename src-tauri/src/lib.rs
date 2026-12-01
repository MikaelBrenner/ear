pub mod audio;
pub mod commands;
pub mod domain;
pub mod error;
pub mod llm;
pub mod models;
pub mod pipeline;
pub mod platform;
pub mod postprocess;
pub mod storage;
pub mod stt;

use std::sync::Arc;

use pipeline::PipelineOrchestrator;
use tokio::sync::RwLock;

/// Shared application state managed by Tauri.
pub struct AppState {
    pub pipeline: Arc<RwLock<PipelineOrchestrator>>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            pipeline: Arc::new(RwLock::new(PipelineOrchestrator::new())),
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ear_lib=info".into()),
        )
        .try_init();

    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            commands::health_check,
            commands::get_pipeline_state,
        ])
        .run(tauri::generate_context!())
        .expect("error while running Ear application");
}
