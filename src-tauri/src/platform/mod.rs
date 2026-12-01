mod secrets;

use serde::{Deserialize, Serialize};

pub use self::secrets::KeyringSecretStore;
use crate::error::EarResult;

/// Foreground application context captured at recording start (Wave 3).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveAppInfo {
    pub app_id: String,
    pub app_name: String,
    pub window_title: Option<String>,
}

/// OS permission status for onboarding (primarily macOS Accessibility & Microphone — Wave 3).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionsStatus {
    pub microphone_granted: bool,
    pub accessibility_granted: bool,
}

/// Cross-platform OS integration traits (Windows & macOS implementations added in Waves 1 & 3).
pub trait SecretStore: Send + Sync {
    fn set_secret(&self, key: &str, value: &str) -> EarResult<()>;
    fn get_secret(&self, key: &str) -> EarResult<Option<String>>;
    fn delete_secret(&self, key: &str) -> EarResult<()>;
    fn has_secret(&self, key: &str) -> EarResult<bool>;
}

pub trait ContextReader: Send + Sync {
    fn active_app(&self) -> EarResult<Option<ActiveAppInfo>>;
    fn selected_text(&self, timeout_ms: u64) -> EarResult<Option<String>>;
}

pub trait PasteService: Send + Sync {
    fn paste_text(&self, text: &str, restore_delay_ms: u64) -> EarResult<()>;
}

pub trait PermissionChecker: Send + Sync {
    fn status(&self) -> EarResult<PermissionsStatus>;
}
