use serde::{Deserialize, Serialize};

/// Metadata for downloadable local STT models (Whisper & NVIDIA Parakeet — Wave 5).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelCatalogEntry {
    pub id: String,
    pub display_name: String,
    pub engine: String,
    pub quantization: String,
    pub disk_size_mb: u64,
    pub estimated_ram_mb: u64,
    pub languages: String,
    pub download_url: String,
    pub sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub status: String,
    pub error: Option<String>,
}
