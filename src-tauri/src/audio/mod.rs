use serde::{Deserialize, Serialize};

use crate::error::EarResult;

/// 16kHz mono float32 audio buffer produced by `AudioCaptureEngine`.
#[derive(Debug, Clone)]
pub struct AudioClip {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
    pub duration_ms: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

/// Cross-platform microphone capture contract (implemented in Wave 2 via `cpal` + `rubato`).
pub trait AudioCaptureEngine: Send + Sync {
    fn list_input_devices(&self) -> EarResult<Vec<AudioDeviceInfo>>;
    fn start(&self, preferred_device_id: Option<&str>) -> EarResult<()>;
    fn stop(&self) -> EarResult<AudioClip>;
    fn cancel(&self) -> EarResult<()>;
}
