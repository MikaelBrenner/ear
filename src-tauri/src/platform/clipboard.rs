use std::{
    fmt,
    sync::Mutex,
    thread,
    time::{Duration, Instant},
};

#[cfg(target_os = "windows")]
use arboard::SetExtWindows;
use arboard::{Clipboard, Error as ClipboardError, ImageData};
use uuid::Uuid;

use crate::error::{EarError, EarResult};

static CLIPBOARD_OPERATION_LOCK: Mutex<()> = Mutex::new(());

/// Owned clipboard data. Debug is deliberately redacted to prevent accidental
/// logging of a user's clipboard contents.
#[derive(Clone, Default)]
pub struct ClipboardSnapshot {
    text: Option<String>,
    image: Option<ImageData<'static>>,
}

impl fmt::Debug for ClipboardSnapshot {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ClipboardSnapshot")
            .field("has_text", &self.text.is_some())
            .field("has_image", &self.image.is_some())
            .finish()
    }
}

impl ClipboardSnapshot {
    pub fn capture() -> EarResult<Self> {
        with_clipboard(|clipboard| {
            let text = match clipboard.get_text() {
                Ok(text) => Some(text),
                Err(ClipboardError::ContentNotAvailable) => None,
                Err(error) => return Err(clipboard_error("read clipboard text", error)),
            };
            let image = match clipboard.get_image() {
                Ok(image) => Some(image),
                Err(ClipboardError::ContentNotAvailable) => None,
                Err(error) => return Err(clipboard_error("read clipboard image", error)),
            };
            Ok(Self { text, image })
        })
    }

    pub fn restore(&self) -> EarResult<()> {
        with_clipboard(|clipboard| restore_snapshot(clipboard, self))
    }
}

pub struct ClipboardRestoreGuard {
    snapshot: ClipboardSnapshot,
    armed: bool,
}

impl ClipboardRestoreGuard {
    pub fn new(snapshot: ClipboardSnapshot) -> Self {
        Self {
            snapshot,
            armed: true,
        }
    }

    pub fn restore_now(mut self) -> EarResult<()> {
        let result = self.snapshot.restore();
        if result.is_ok() {
            self.armed = false;
        }
        result
    }
}

impl Drop for ClipboardRestoreGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = self.snapshot.restore();
        }
    }
}

pub fn write_clipboard_text(text: &str) -> EarResult<()> {
    with_clipboard(|clipboard| {
        #[cfg(target_os = "windows")]
        {
            clipboard
                .set()
                .exclude_from_history()
                .exclude_from_cloud()
                .text(text.to_string())
                .map_err(|error| clipboard_error("write clipboard text", error))
        }
        #[cfg(not(target_os = "windows"))]
        {
            clipboard
                .set_text(text.to_string())
                .map_err(|error| clipboard_error("write clipboard text", error))
        }
    })
}

pub fn read_clipboard_text() -> EarResult<Option<String>> {
    with_clipboard(read_text)
}

/// Restore only when the clipboard still contains Ear's output. A newer copy
/// operation by the user must never be overwritten by the delayed restore.
pub fn restore_if_unchanged(snapshot: &ClipboardSnapshot, output: &str) -> EarResult<bool> {
    with_clipboard(|clipboard| {
        let current_text = read_text(clipboard)?;
        if !restoration_matches(current_text.as_deref(), output) {
            return Ok(false);
        }
        restore_snapshot(clipboard, snapshot)?;
        Ok(true)
    })
}

pub fn selected_text_with_clipboard_fallback(
    timeout_ms: u64,
    send_copy: impl FnOnce() -> EarResult<()>,
) -> EarResult<Option<String>> {
    let started = Instant::now();
    let timeout = Duration::from_millis(timeout_ms.min(120));
    let snapshot = ClipboardSnapshot::capture()?;
    let guard = ClipboardRestoreGuard::new(snapshot);
    let sentinel = format!("__EAR_SELECTION_{}__", Uuid::new_v4());
    write_clipboard_text(&sentinel)?;
    send_copy()?;

    let wait_budget = timeout
        .checked_sub(started.elapsed())
        .unwrap_or_default()
        .min(Duration::from_millis(80));
    let deadline = Instant::now() + wait_budget;
    loop {
        if let Some(text) = read_clipboard_text()? {
            if text != sentinel {
                guard.restore_now()?;
                return Ok(Some(text));
            }
        }
        if Instant::now() >= deadline {
            guard.restore_now()?;
            return Ok(None);
        }
        thread::sleep(
            Duration::from_millis(4).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
}

pub fn paste_text_preserving_clipboard(
    output: &str,
    restore_delay_ms: u64,
    target_is_valid: impl FnOnce() -> bool,
    send_paste: impl FnOnce() -> EarResult<()>,
) -> EarResult<()> {
    let snapshot = ClipboardSnapshot::capture()?;
    write_clipboard_text(output)?;
    thread::sleep(Duration::from_millis(20));

    if !target_is_valid() {
        return Err(EarError::Platform(
            "no valid foreground paste target; output remains on the clipboard".to_string(),
        ));
    }
    // On paste failure the output intentionally remains available for manual paste.
    send_paste()?;

    let output = output.to_string();
    thread::Builder::new()
        .name("ear-clipboard-restore".to_string())
        .spawn(move || {
            thread::sleep(Duration::from_millis(restore_delay_ms));
            if let Err(error) = restore_if_unchanged(&snapshot, &output) {
                tracing::warn!(%error, "failed to restore clipboard after paste");
            }
        })
        .map_err(|error| {
            EarError::Platform(format!("failed to schedule clipboard restore: {error}"))
        })?;
    Ok(())
}

pub fn restoration_matches(current_text: Option<&str>, output: &str) -> bool {
    current_text == Some(output)
}

fn with_clipboard<T>(operation: impl FnOnce(&mut Clipboard) -> EarResult<T> + Send) -> EarResult<T>
where
    T: Send,
{
    #[cfg(target_os = "macos")]
    {
        if objc2::MainThreadMarker::new().is_some() {
            return with_clipboard_direct(operation);
        }
        // NSPasteboard is AppKit state. Execute arboard operations on the main
        // queue even when called by AX workers or delayed restore threads.
        return dispatch::Queue::main().exec_sync(|| with_clipboard_direct(operation));
    }
    #[cfg(not(target_os = "macos"))]
    {
        with_clipboard_direct(operation)
    }
}

fn with_clipboard_direct<T>(
    operation: impl FnOnce(&mut Clipboard) -> EarResult<T>,
) -> EarResult<T> {
    let _guard = CLIPBOARD_OPERATION_LOCK
        .lock()
        .map_err(|_| EarError::Platform("clipboard operation lock is poisoned".to_string()))?;
    let mut clipboard =
        Clipboard::new().map_err(|error| clipboard_error("open clipboard", error))?;
    operation(&mut clipboard)
}

fn read_text(clipboard: &mut Clipboard) -> EarResult<Option<String>> {
    match clipboard.get_text() {
        Ok(text) => Ok(Some(text)),
        Err(ClipboardError::ContentNotAvailable) => Ok(None),
        Err(error) => Err(clipboard_error("read clipboard text", error)),
    }
}

fn restore_snapshot(clipboard: &mut Clipboard, snapshot: &ClipboardSnapshot) -> EarResult<()> {
    // Arboard exposes one payload at a time. Prefer text when both formats were
    // advertised; native rich/binary preservation can refine this contract later.
    if let Some(text) = &snapshot.text {
        clipboard
            .set_text(text.clone())
            .map_err(|error| clipboard_error("restore clipboard text", error))
    } else if let Some(image) = &snapshot.image {
        clipboard
            .set_image(image.clone())
            .map_err(|error| clipboard_error("restore clipboard image", error))
    } else {
        clipboard
            .clear()
            .map_err(|error| clipboard_error("restore empty clipboard", error))
    }
}

fn clipboard_error(operation: &str, error: ClipboardError) -> EarError {
    EarError::Platform(format!("failed to {operation}: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delayed_restore_requires_the_exact_output_to_remain_current() {
        assert!(restoration_matches(Some("Ear output"), "Ear output"));
        assert!(!restoration_matches(Some("new user copy"), "Ear output"));
        assert!(!restoration_matches(None, "Ear output"));
        assert!(!restoration_matches(Some("Ear output "), "Ear output"));
    }

    #[test]
    fn snapshot_debug_is_redacted() {
        let snapshot = ClipboardSnapshot {
            text: Some("sensitive clipboard text".to_string()),
            image: None,
        };
        let debug = format!("{snapshot:?}");
        assert!(debug.contains("has_text: true"));
        assert!(!debug.contains("sensitive clipboard text"));
    }

    #[test]
    #[ignore = "uses the real OS clipboard with disposable text"]
    fn disposable_clipboard_round_trip_preserves_original_contents() {
        let original = ClipboardSnapshot::capture().expect("capture original");
        let original_guard = ClipboardRestoreGuard::new(original);
        write_clipboard_text("ear-disposable-before").expect("seed clipboard");
        let before_paste = ClipboardSnapshot::capture().expect("capture seeded clipboard");
        write_clipboard_text("ear-disposable-output").expect("write output");

        assert!(restore_if_unchanged(&before_paste, "ear-disposable-output").expect("restore"));
        assert_eq!(
            read_clipboard_text().expect("read restored").as_deref(),
            Some("ear-disposable-before")
        );
        original_guard
            .restore_now()
            .expect("restore user clipboard");
    }
}
