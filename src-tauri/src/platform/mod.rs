pub mod clipboard;
pub mod hotkeys;
#[cfg(target_os = "macos")]
mod macos;
pub mod overlay;
mod secrets;
#[cfg(target_os = "windows")]
mod windows;

use std::sync::Arc;

pub use self::secrets::KeyringSecretStore;
pub use crate::domain::{ActiveAppInfo, PermissionsStatus};
use crate::{
    domain::{ActivationRule, HotkeyConfig, PermissionKind},
    error::EarResult,
};
use hotkeys::HotkeyAction;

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
    fn running_apps(&self) -> EarResult<Vec<ActivationRule>>;
}

pub trait PasteService: Send + Sync {
    fn paste_text(&self, text: &str, restore_delay_ms: u64) -> EarResult<()>;
}

pub trait PermissionChecker: Send + Sync {
    fn status(&self) -> EarResult<PermissionsStatus>;
    fn request(&self, permission: PermissionKind) -> EarResult<PermissionsStatus>;
}

pub trait HotkeyActionSink: Send + Sync {
    fn dispatch(&self, action: HotkeyAction);
}

pub trait HotkeyManager: Send + Sync {
    fn start(&self, config: &HotkeyConfig, sink: Arc<dyn HotkeyActionSink>) -> EarResult<()>;
    fn stop(&self) -> EarResult<()>;
}

pub trait OverlayController: Send + Sync {
    fn show(&self) -> EarResult<()>;
    fn hide(&self) -> EarResult<()>;
    fn is_visible(&self) -> EarResult<bool>;
    fn set_mini_mode(&self, mini_mode: bool) -> EarResult<()>;
    fn remember_current_position(&self) -> EarResult<()>;
}

#[cfg(target_os = "windows")]
pub fn native_hotkey_manager() -> Arc<dyn HotkeyManager> {
    Arc::new(windows::WindowsHotkeyManager::new())
}

#[cfg(target_os = "macos")]
pub fn native_hotkey_manager() -> Arc<dyn HotkeyManager> {
    Arc::new(macos::MacHotkeyManager::new())
}

#[cfg(target_os = "windows")]
pub fn native_context_reader() -> Arc<dyn ContextReader> {
    Arc::new(windows::WindowsContextReader::new())
}

#[cfg(target_os = "macos")]
pub fn native_context_reader() -> Arc<dyn ContextReader> {
    Arc::new(macos::MacContextReader::new())
}

#[cfg(target_os = "windows")]
pub fn native_paste_service() -> Arc<dyn PasteService> {
    Arc::new(windows::WindowsPasteService::new())
}

#[cfg(target_os = "macos")]
pub fn native_paste_service() -> Arc<dyn PasteService> {
    Arc::new(macos::MacPasteService::new())
}

#[cfg(target_os = "windows")]
pub fn native_permission_checker() -> Arc<dyn PermissionChecker> {
    Arc::new(windows::WindowsPermissionChecker::new())
}

#[cfg(target_os = "macos")]
pub fn native_permission_checker() -> Arc<dyn PermissionChecker> {
    Arc::new(macos::MacPermissionChecker::new())
}

#[cfg(target_os = "windows")]
pub fn set_launch_at_login(enabled: bool) -> EarResult<()> {
    windows::set_launch_at_login(enabled)
}

#[cfg(target_os = "macos")]
pub fn set_launch_at_login(enabled: bool) -> EarResult<()> {
    macos::set_launch_at_login(enabled)
}
