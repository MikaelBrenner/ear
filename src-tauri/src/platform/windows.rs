//! Windows implementation of the platform contracts in [`super`].
//!
//! Everything that touches Win32/COM stays in this file. The global hotkey hook
//! owns a dedicated thread with its own message pump; the low-level hook
//! procedure itself never blocks, logs, allocates Tauri objects, or shares a
//! mutex with the rest of the application.

use std::{
    cell::RefCell,
    collections::HashSet,
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender},
        Arc, Mutex, PoisonError,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use crossbeam_channel::{bounded, Receiver, Sender};
use windows::{
    core::{Interface, BOOL, PCWSTR},
    Win32::{
        Foundation::{
            CloseHandle, GetLastError, SetLastError, ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, HANDLE,
            HINSTANCE, HWND, LPARAM, LRESULT, WPARAM,
        },
        System::{
            Com::{
                CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
                COINIT_MULTITHREADED,
            },
            LibraryLoader::GetModuleHandleW,
            Registry::{
                RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegSetValueExW, HKEY,
                HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ,
            },
            Threading::{
                GetCurrentProcessId, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
                PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
            },
        },
        UI::{
            Accessibility::{
                CUIAutomation, CUIAutomation8, IUIAutomation, IUIAutomation2,
                IUIAutomationTextPattern, UIA_TextPatternId,
            },
            Input::KeyboardAndMouse::{
                GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
                KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_LWIN,
                VK_MENU, VK_RWIN, VK_SHIFT, VK_V,
            },
            WindowsAndMessaging::{
                CallNextHookEx, DispatchMessageW, EnumWindows, GetForegroundWindow, GetMessageW,
                GetWindowLongPtrW, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId,
                IsWindow, IsWindowVisible, PeekMessageW, PostThreadMessageW, SetWindowLongPtrW,
                SetWindowPos, SetWindowsHookExW, ShowWindow, TranslateMessage, UnhookWindowsHookEx,
                GWL_EXSTYLE, HC_ACTION, HWND_TOPMOST, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
                PM_NOREMOVE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER,
                SWP_NOSIZE, SWP_SHOWWINDOW, SW_SHOWNOACTIVATE, WH_KEYBOARD_LL, WM_KEYDOWN,
                WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_USER, WS_EX_APPWINDOW,
                WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            },
        },
    },
};

use super::{
    clipboard::{paste_text_preserving_clipboard, selected_text_with_clipboard_fallback},
    hotkeys::{HotkeyAction, HotkeyDispatch, HotkeyEngine, HotkeyKey, RawKeyEvent, RawKeyState},
    ActiveAppInfo, ContextReader, HotkeyActionSink, HotkeyManager, PasteService, PermissionChecker,
    PermissionsStatus,
};
use crate::{
    domain::{ActivationRule, HotkeyConfig, PermissionKind},
    error::{EarError, EarResult},
};

/// Maximum number of queued actions between the hook thread and the dispatcher.
/// The hook uses `try_send` and drops actions instead of ever blocking input.
const ACTION_QUEUE_CAPACITY: usize = 64;
/// Marker written to `KEYBDINPUT::dwExtraInfo` for injected Ear keystrokes.
const EAR_INPUT_MARKER: usize = 0x4541_5221;
/// How long `start` waits for the hook thread to report readiness.
const HOOK_START_TIMEOUT: Duration = Duration::from_secs(3);
/// Per-call UIA connection/transaction timeout (milliseconds).
const UIA_TIMEOUT_MS: u32 = 100;
/// Portion of the selection budget reserved for the UIA path before falling back.
const UIA_PROBE_BUDGET_MS: u64 = 70;
/// Hard bound for a single `selected_text` capture (milliseconds).
const SELECTED_TEXT_BUDGET_MS: u64 = 120;
/// Minimum useful clipboard-fallback budget; below this, skip the fallback.
const MIN_FALLBACK_BUDGET_MS: u64 = 20;
/// How long paste waits for modifiers to be released before giving up.
const MODIFIER_RELEASE_WAIT: Duration = Duration::from_millis(300);
/// Poll interval while waiting for modifiers to be released.
const MODIFIER_POLL_INTERVAL: Duration = Duration::from_millis(5);

const PASS: HotkeyDispatch = HotkeyDispatch {
    action: None,
    consume: false,
};

// ---------------------------------------------------------------------------
// Global hotkeys: dedicated WH_KEYBOARD_LL thread + bounded action queue
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HookMessage {
    Action(HotkeyAction),
    Stop,
}

/// Thread-local state used exclusively by the hook thread's callback. Because
/// `WH_KEYBOARD_LL` procedures run on the installing thread, no synchronization
/// primitive is needed (or wanted) inside the callback.
struct HookState {
    engine: HotkeyEngine,
    sender: Sender<HookMessage>,
}

thread_local! {
    static HOOK_STATE: RefCell<Option<HookState>> = const { RefCell::new(None) };
}

/// Windows global hotkey manager. Holds at most one running hook thread.
pub struct WindowsHotkeyManager {
    state: Mutex<Option<RunningHook>>,
}

impl WindowsHotkeyManager {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(None),
        }
    }
}

impl Default for WindowsHotkeyManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for WindowsHotkeyManager {
    fn drop(&mut self) {
        let _ = HotkeyManager::stop(self);
    }
}

impl HotkeyManager for WindowsHotkeyManager {
    fn start(&self, config: &HotkeyConfig, sink: Arc<dyn HotkeyActionSink>) -> EarResult<()> {
        self.stop()?;
        let running = RunningHook::start(config, sink)?;
        *self.state.lock().unwrap_or_else(PoisonError::into_inner) = Some(running);
        Ok(())
    }

    fn stop(&self) -> EarResult<()> {
        let running = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        match running {
            Some(mut running) => running.shutdown(),
            None => Ok(()),
        }
    }
}

struct RunningHook {
    thread_id: Option<u32>,
    hook_thread: Option<JoinHandle<()>>,
    dispatcher_thread: Option<JoinHandle<()>>,
    sender: Option<Sender<HookMessage>>,
}

impl RunningHook {
    fn start(config: &HotkeyConfig, sink: Arc<dyn HotkeyActionSink>) -> EarResult<Self> {
        let (sender, receiver) = bounded::<HookMessage>(ACTION_QUEUE_CAPACITY);
        let dispatcher_thread = thread::Builder::new()
            .name("ear-hotkey-dispatch".to_string())
            .spawn(move || dispatch_actions(receiver, sink))
            .map_err(|error| {
                EarError::Platform(format!("failed to start hotkey dispatcher: {error}"))
            })?;

        let (init_sender, init_receiver) = mpsc::sync_channel::<EarResult<u32>>(1);
        let known_thread_id = Arc::new(AtomicU32::new(0));
        let hook_config = config.clone();
        let hook_sender = sender.clone();
        let hook_thread_id = Arc::clone(&known_thread_id);
        let hook_thread = match thread::Builder::new()
            .name("ear-hotkey-hook".to_string())
            .spawn(move || run_hook_thread(hook_config, hook_sender, hook_thread_id, init_sender))
        {
            Ok(handle) => handle,
            Err(error) => {
                drop(sender);
                let _ = dispatcher_thread.join();
                return Err(EarError::Platform(format!(
                    "failed to start hotkey hook thread: {error}"
                )));
            }
        };

        match init_receiver.recv_timeout(HOOK_START_TIMEOUT) {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id: Some(thread_id),
                hook_thread: Some(hook_thread),
                dispatcher_thread: Some(dispatcher_thread),
                sender: Some(sender),
            }),
            Ok(Err(error)) => {
                let _ = hook_thread.join();
                drop(sender);
                let _ = dispatcher_thread.join();
                Err(error)
            }
            Err(RecvTimeoutError::Timeout) => {
                let thread_id = known_thread_id.load(Ordering::Acquire);
                if thread_id != 0 {
                    post_quit(thread_id);
                }
                let _ = hook_thread.join();
                drop(sender);
                let _ = dispatcher_thread.join();
                Err(EarError::Platform(
                    "timed out while installing the global keyboard hook".to_string(),
                ))
            }
            Err(RecvTimeoutError::Disconnected) => {
                let _ = hook_thread.join();
                drop(sender);
                let _ = dispatcher_thread.join();
                Err(EarError::Platform(
                    "hotkey hook thread exited before reporting readiness".to_string(),
                ))
            }
        }
    }

    fn shutdown(&mut self) -> EarResult<()> {
        let mut result = Ok(());
        if let Some(thread_id) = self.thread_id.take() {
            post_quit(thread_id);
        }
        if let Some(handle) = self.hook_thread.take() {
            if handle.join().is_err() {
                result = Err(EarError::Platform(
                    "Windows hotkey hook thread panicked".to_string(),
                ));
            }
        }
        // The hook thread's sender clone is gone after the join, so dropping the
        // last sender disconnects the queue and the dispatcher drains and exits.
        self.sender.take();
        if let Some(handle) = self.dispatcher_thread.take() {
            if handle.join().is_err() && result.is_ok() {
                result = Err(EarError::Platform(
                    "Windows hotkey action dispatcher panicked".to_string(),
                ));
            }
        }
        result
    }
}

impl Drop for RunningHook {
    fn drop(&mut self) {
        let _ = self.shutdown();
    }
}

fn run_hook_thread(
    config: HotkeyConfig,
    sender: Sender<HookMessage>,
    published_thread_id: Arc<AtomicU32>,
    init: SyncSender<EarResult<u32>>,
) {
    // SAFETY: GetCurrentThreadId has no preconditions and returns the OS id of
    // the calling thread, which is the thread that owns the hook.
    let thread_id = unsafe { GetCurrentThreadId() };
    published_thread_id.store(thread_id, Ordering::Release);

    let engine = match HotkeyEngine::new(&config) {
        Ok(engine) => engine,
        Err(error) => {
            let _ = init.send(Err(error));
            return;
        }
    };

    // SAFETY: GetModuleHandleW(None) only queries the module handle of the
    // current executable and does not transfer ownership. The handle is used as
    // the hook module for the lifetime of the process.
    let hinstance = match unsafe { GetModuleHandleW(None) } {
        Ok(module) => HINSTANCE::from(module),
        Err(error) => {
            let _ = init.send(Err(platform_error("resolve the executable module", error)));
            return;
        }
    };

    // Publish the engine before installing the hook so an early callback can
    // never observe an uninitialized thread-local state.
    HOOK_STATE.with(|slot| {
        *slot.borrow_mut() = Some(HookState {
            engine,
            sender: sender.clone(),
        });
    });

    // SAFETY: WH_KEYBOARD_LL hooks are installed with hMod set to the current
    // module and dwThreadId 0 for a global hook. The callback is an
    // `extern "system"` function that catches panics and never unwinds.
    let hook = match unsafe {
        SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(low_level_keyboard_proc),
            Some(hinstance),
            0,
        )
    } {
        Ok(hook) => hook,
        Err(error) => {
            HOOK_STATE.with(|slot| {
                slot.borrow_mut().take();
            });
            let _ = init.send(Err(platform_error(
                "install the global keyboard hook",
                error,
            )));
            return;
        }
    };

    // Force creation of this thread's message queue before publishing readiness.
    // Otherwise PostThreadMessageW(WM_QUIT) from stop() can race the first
    // GetMessageW call and be lost.
    let mut message = MSG::default();
    // SAFETY: MSG is a plain out-parameter; PM_NOREMOVE inspects the queue
    // without removing a message. A NULL window filter requests thread messages.
    unsafe {
        let _ = PeekMessageW(&mut message, None, WM_USER, WM_USER, PM_NOREMOVE);
    }

    if init.send(Ok(thread_id)).is_err() {
        HOOK_STATE.with(|slot| {
            slot.borrow_mut().take();
        });
        // SAFETY: `hook` was returned by SetWindowsHookExW above and is unhooked
        // exactly once on this path.
        let _ = unsafe { UnhookWindowsHookEx(hook) };
        let _ = sender.send(HookMessage::Stop);
        return;
    }

    loop {
        let mut message = MSG::default();
        // SAFETY: GetMessageW writes into the initialized MSG and blocks until a
        // message arrives. A NULL window retrieves thread messages, which is how
        // stop() delivers WM_QUIT.
        let result = unsafe { GetMessageW(&mut message, None, 0, 0) };
        if result.0 == -1 {
            tracing::error!("Windows hotkey message loop stopped with GetMessageW = -1");
            break;
        }
        if result.0 == 0 {
            break;
        }
        // SAFETY: TranslateMessage and DispatchMessageW only inspect the MSG
        // that GetMessageW just filled in.
        unsafe {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    HOOK_STATE.with(|slot| {
        slot.borrow_mut().take();
    });
    // SAFETY: `hook` is still installed and owned by this function; unhook it
    // exactly once before the thread exits.
    if let Err(error) = unsafe { UnhookWindowsHookEx(hook) } {
        tracing::warn!(%error, "failed to unhook the Windows keyboard hook");
    }
    let _ = sender.send(HookMessage::Stop);
}

fn dispatch_actions(receiver: Receiver<HookMessage>, sink: Arc<dyn HotkeyActionSink>) {
    while let Ok(message) = receiver.recv() {
        match message {
            HookMessage::Action(action) => {
                // A sink panic must never take down the dispatcher or the hook.
                if catch_unwind(AssertUnwindSafe(|| sink.dispatch(action))).is_err() {
                    tracing::error!("hotkey action sink panicked");
                }
            }
            HookMessage::Stop => break,
        }
    }
}

fn post_quit(thread_id: u32) {
    // SAFETY: PostThreadMessageW posts a WM_QUIT (which carries no payload) to
    // the message queue of the given thread. Failure simply means the thread has
    // already stopped; the subsequent join observes that.
    let _ = unsafe { PostThreadMessageW(thread_id, WM_QUIT, WPARAM(0), LPARAM(0)) };
}

/// Low-level keyboard hook. This runs on the dedicated hook thread and must stay
/// allocation-light, lock-free, and panic-free.
unsafe extern "system" fn low_level_keyboard_proc(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code < HC_ACTION as i32 {
        // SAFETY: forwards an unprocessed hook notification to the next hook in
        // the chain without dereferencing any pointer.
        return unsafe { CallNextHookEx(None, code, wparam, lparam) };
    }

    let dispatch = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: for HC_ACTION keyboard hook notifications Windows passes a
        // valid KBDLLHOOKSTRUCT pointer in lparam. We only read the struct for
        // the duration of this callback.
        let keyboard = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if keyboard.flags.contains(LLKHF_INJECTED) || keyboard.dwExtraInfo == EAR_INPUT_MARKER {
            return PASS;
        }
        let state = match wparam.0 as u32 {
            WM_KEYDOWN | WM_SYSKEYDOWN => RawKeyState::Down,
            WM_KEYUP | WM_SYSKEYUP => RawKeyState::Up,
            _ => return PASS,
        };
        let event = RawKeyEvent {
            key: map_virtual_key(keyboard.vkCode),
            state,
            timestamp_ms: u64::from(keyboard.time),
        };
        HOOK_STATE.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                return PASS;
            };
            let Some(hook) = slot.as_mut() else {
                return PASS;
            };
            let dispatch = hook.engine.handle_raw(event);
            if let Some(action) = dispatch.action {
                // Never block the hook: drop the action if the bounded queue is
                // momentarily full rather than stalling system-wide input.
                let _ = hook.sender.try_send(HookMessage::Action(action));
            }
            dispatch
        })
    }));

    match dispatch {
        Ok(dispatch) if dispatch.consume => LRESULT(1),
        // SAFETY: forwards the unhandled keystroke to the next hook; code,
        // wparam, and lparam are passed through unchanged.
        _ => unsafe { CallNextHookEx(None, code, wparam, lparam) },
    }
}

fn map_virtual_key(code: u32) -> HotkeyKey {
    match code {
        0x20 => HotkeyKey::Space,                                // VK_SPACE
        0x1B => HotkeyKey::Escape,                               // VK_ESCAPE
        0x0D => HotkeyKey::Enter,                                // VK_RETURN
        0x09 => HotkeyKey::Tab,                                  // VK_TAB
        0x11 => HotkeyKey::Control,                              // VK_CONTROL (generic)
        0x10 => HotkeyKey::Shift,                                // VK_SHIFT (generic)
        0x12 => HotkeyKey::Alt,                                  // VK_MENU (generic)
        0xA0 => HotkeyKey::LeftShift,                            // VK_LSHIFT
        0xA1 => HotkeyKey::RightShift,                           // VK_RSHIFT
        0xA2 => HotkeyKey::LeftControl,                          // VK_LCONTROL
        0xA3 => HotkeyKey::RightControl,                         // VK_RCONTROL
        0xA4 => HotkeyKey::LeftAlt,                              // VK_LMENU
        0xA5 => HotkeyKey::RightAlt,                             // VK_RMENU
        0x5B => HotkeyKey::LeftMeta,                             // VK_LWIN
        0x5C => HotkeyKey::RightMeta,                            // VK_RWIN
        0x70..=0x87 => HotkeyKey::Function((code - 0x6F) as u8), // VK_F1..VK_F24
        // VK codes for digits and letters are their ASCII uppercase values.
        0x30..=0x39 | 0x41..=0x5A => HotkeyKey::Letter(char::from(code as u8).to_ascii_uppercase()),
        other => HotkeyKey::Other(other),
    }
}

// ---------------------------------------------------------------------------
// Context reading: active app + boundedly selected text
// ---------------------------------------------------------------------------

pub struct WindowsContextReader;

impl WindowsContextReader {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WindowsContextReader {
    fn default() -> Self {
        Self::new()
    }
}

impl ContextReader for WindowsContextReader {
    fn active_app(&self) -> EarResult<Option<ActiveAppInfo>> {
        let Some(window) = foreground_window() else {
            return Ok(None);
        };
        let mut process_id = 0u32;
        // SAFETY: `window` is a live HWND from GetForegroundWindow and
        // `process_id` is a valid out-parameter.
        let thread_id = unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
        if thread_id == 0 || process_id == 0 {
            return Ok(None);
        }

        let path = process_image_path(process_id);
        let identity = path.as_deref().and_then(app_identity_from_path);
        let (app_id, app_name) =
            identity.unwrap_or_else(|| ("unknown".to_string(), "Unknown application".to_string()));
        Ok(Some(ActiveAppInfo {
            app_id,
            app_name,
            window_title: window_title(window),
        }))
    }

    fn selected_text(&self, timeout_ms: u64) -> EarResult<Option<String>> {
        let budget_ms = timeout_ms.clamp(10, SELECTED_TEXT_BUDGET_MS);
        let started = Instant::now();

        // Primary path: UIA `TextPattern` selection, which never touches the
        // clipboard. The outer receive is bounded independently of the provider
        // so a hung accessibility provider can never stall recording startup.
        let uia_budget = Duration::from_millis(budget_ms.min(UIA_PROBE_BUDGET_MS));
        if let Some(text) = uia_selected_text(uia_budget) {
            return Ok(Some(text));
        }

        // Fallback path: only with a remaining budget, and never while the user
        // is still holding modifiers (Ctrl+C would mean something else).
        let elapsed = started.elapsed();
        let budget = Duration::from_millis(budget_ms);
        if elapsed >= budget || modifiers_are_down() {
            return Ok(None);
        }
        let remaining = budget - elapsed;
        if remaining < Duration::from_millis(MIN_FALLBACK_BUDGET_MS) {
            return Ok(None);
        }
        let remaining_ms = u64::try_from(remaining.as_millis())
            .unwrap_or(SELECTED_TEXT_BUDGET_MS)
            .min(SELECTED_TEXT_BUDGET_MS);
        selected_text_with_clipboard_fallback(remaining_ms, send_copy_shortcut)
    }

    fn running_apps(&self) -> EarResult<Vec<ActivationRule>> {
        let mut collector = RunningAppsCollector {
            current_pid: unsafe { GetCurrentProcessId() },
            seen_ids: HashSet::new(),
            apps: Vec::new(),
        };
        let ptr = (&mut collector as *mut RunningAppsCollector) as isize;
        // SAFETY: `collector` outlives EnumWindows synchronously on this thread.
        let _ = unsafe { EnumWindows(Some(enum_running_app_window), LPARAM(ptr)) };
        collector.apps.sort_by(|left, right| {
            left.display_name
                .to_ascii_lowercase()
                .cmp(&right.display_name.to_ascii_lowercase())
                .then_with(|| left.app_id.cmp(&right.app_id))
        });
        Ok(collector.apps)
    }
}

struct RunningAppsCollector {
    current_pid: u32,
    seen_ids: HashSet<String>,
    apps: Vec<ActivationRule>,
}

unsafe extern "system" fn enum_running_app_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if !unsafe { IsWindowVisible(hwnd) }.as_bool() {
        return BOOL(1);
    }
    if unsafe { GetWindowTextLengthW(hwnd) } <= 0 {
        return BOOL(1);
    }
    let mut process_id = 0u32;
    let thread_id = unsafe { GetWindowThreadProcessId(hwnd, Some(&mut process_id)) };
    if thread_id == 0 || process_id == 0 {
        return BOOL(1);
    }
    let collector = unsafe { &mut *(lparam.0 as *mut RunningAppsCollector) };
    if process_id == collector.current_pid {
        return BOOL(1);
    }
    let Some(path) = process_image_path(process_id) else {
        return BOOL(1);
    };
    let Some((app_id, display_name)) = app_identity_from_path(&path) else {
        return BOOL(1);
    };
    if collector.seen_ids.insert(app_id.clone()) {
        collector.apps.push(ActivationRule {
            app_id,
            display_name,
        });
    }
    BOOL(1)
}

fn foreground_window() -> Option<HWND> {
    // SAFETY: GetForegroundWindow has no preconditions; it returns NULL when no
    // window currently has foreground focus.
    let window = unsafe { GetForegroundWindow() };
    (!window.0.is_null()).then_some(window)
}

fn process_image_path(process_id: u32) -> Option<PathBuf> {
    // SAFETY: OpenProcess is called with least-privilege query rights for the
    // foreground process id reported by the OS. On success ownership of the
    // handle transfers to ProcessHandle, which closes it exactly once.
    let handle = ProcessHandle(
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process_id) }.ok()?,
    );
    let mut buffer = vec![0u16; 32_768];
    let mut length = buffer.len() as u32;
    // SAFETY: `buffer` is valid for `length` UTF-16 code units, `length` is a
    // valid in/out pointer, and the process handle is owned by ProcessHandle.
    unsafe {
        QueryFullProcessImageNameW(
            handle.0,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    if length == 0 {
        return None;
    }
    let length = usize::try_from(length).ok()?.min(buffer.len());
    Some(PathBuf::from(String::from_utf16_lossy(&buffer[..length])))
}

fn window_title(window: HWND) -> Option<String> {
    // SAFETY: GetWindowTextLengthW only reads the length of the window title.
    let length = unsafe { GetWindowTextLengthW(window) };
    if length <= 0 {
        return None;
    }
    let capacity = usize::try_from(length).ok()?.saturating_add(1).min(4096);
    let mut buffer = vec![0u16; capacity];
    // SAFETY: `buffer` is valid for `capacity` UTF-16 values and the returned
    // character count is bounded by that capacity.
    let copied = unsafe { GetWindowTextW(window, &mut buffer) };
    if copied <= 0 {
        return None;
    }
    let copied = usize::try_from(copied).ok()?.min(buffer.len());
    let title = String::from_utf16_lossy(&buffer[..copied]);
    let title = title.trim();
    (!title.is_empty()).then(|| title.to_string())
}

fn app_identity_from_path(path: &Path) -> Option<(String, String)> {
    let stem = path.file_stem()?.to_string_lossy();
    let name = stem.trim();
    if name.is_empty() {
        return None;
    }
    Some((name.to_ascii_lowercase(), name.to_string()))
}

fn uia_selected_text(budget: Duration) -> Option<String> {
    let (sender, receiver) = mpsc::sync_channel::<Option<String>>(1);
    let spawned = thread::Builder::new()
        .name("ear-uia-selection".to_string())
        .spawn(move || {
            let _ = sender.try_send(uia_selected_text_worker());
        });
    if spawned.is_err() {
        return None;
    }
    receiver.recv_timeout(budget).unwrap_or_default()
}

fn uia_selected_text_worker() -> Option<String> {
    // SAFETY: this is a dedicated thread created solely for UIA work. COM is
    // initialized to MTA before any UIA object is created and uninitialized
    // before returning. Every COM interface is a scoped Rust wrapper and is
    // released on this same thread before the unsafe block ends.
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_MULTITHREADED).is_ok();
        let text = (|| -> Option<String> {
            let automation: IUIAutomation =
                CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
                    .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))
                    .ok()?;
            if let Ok(automation2) = automation.cast::<IUIAutomation2>() {
                // UIA must never move focus while Ear inspects the selection.
                let _ = automation2.SetAutoSetFocus(false);
                let _ = automation2.SetConnectionTimeout(UIA_TIMEOUT_MS);
                let _ = automation2.SetTransactionTimeout(UIA_TIMEOUT_MS);
            }
            let focused = automation.GetFocusedElement().ok()?;
            let pattern: IUIAutomationTextPattern =
                focused.GetCurrentPatternAs(UIA_TextPatternId).ok()?;
            let selection = pattern.GetSelection().ok()?;
            if selection.Length().ok()? <= 0 {
                return None;
            }
            let range = selection.GetElement(0).ok()?;
            let text = range.GetText(-1).ok()?.to_string();
            (!text.trim().is_empty()).then_some(text)
        })();
        if initialized {
            CoUninitialize();
        }
        text
    }
}

fn modifiers_are_down() -> bool {
    let is_down = |key: VIRTUAL_KEY| -> bool {
        // SAFETY: GetAsyncKeyState only reads the current async key state. Ear
        // does not rely on the low-order "pressed since last query" bit.
        let state = unsafe { GetAsyncKeyState(i32::from(key.0)) };
        (state as u16 & 0x8000) != 0
    };
    is_down(VK_CONTROL)
        || is_down(VK_SHIFT)
        || is_down(VK_MENU)
        || is_down(VK_LWIN)
        || is_down(VK_RWIN)
}

fn wait_for_modifiers_release(max_wait: Duration) -> bool {
    let deadline = Instant::now() + max_wait;
    while modifiers_are_down() {
        if Instant::now() >= deadline {
            return false;
        }
        thread::sleep(MODIFIER_POLL_INTERVAL);
    }
    true
}

fn send_copy_shortcut() -> EarResult<()> {
    send_shortcut(VK_CONTROL, VK_C)
}

fn send_shortcut(modifier: VIRTUAL_KEY, key: VIRTUAL_KEY) -> EarResult<()> {
    let inputs = [
        keyboard_input(modifier, false),
        keyboard_input(key, false),
        keyboard_input(key, true),
        keyboard_input(modifier, true),
    ];
    // SAFETY: `inputs` is a fully initialized fixed array of keyboard INPUT
    // records and SendInput only reads it. The exact structure size is passed so
    // the OS validates the layout.
    let sent = unsafe { SendInput(&inputs, std::mem::size_of::<INPUT>() as i32) };
    if sent != inputs.len() as u32 {
        return Err(EarError::Platform(format!(
            "failed to inject keyboard shortcut: {}",
            win32_error_message()
        )));
    }
    Ok(())
}

fn keyboard_input(key: VIRTUAL_KEY, key_up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                wScan: 0,
                dwFlags: if key_up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS::default()
                },
                time: 0,
                dwExtraInfo: EAR_INPUT_MARKER,
            },
        },
    }
}

// ---------------------------------------------------------------------------
// Clipboard-preserving paste
// ---------------------------------------------------------------------------

pub struct WindowsPasteService;

impl WindowsPasteService {
    pub fn new() -> Self {
        Self
    }
}

impl Default for WindowsPasteService {
    fn default() -> Self {
        Self::new()
    }
}

impl PasteService for WindowsPasteService {
    fn paste_text(&self, text: &str, restore_delay_ms: u64) -> EarResult<()> {
        paste_text_preserving_clipboard(
            text,
            restore_delay_ms,
            foreground_is_external_process,
            || {
                // Avoid turning Ctrl+V into Ctrl+Alt+V while the hotkey chord is
                // still being released. On timeout the output stays on the
                // clipboard so the user can paste it manually.
                if !wait_for_modifiers_release(MODIFIER_RELEASE_WAIT) {
                    return Err(EarError::Platform(
                        "modifier keys are still held; output remains on the clipboard".to_string(),
                    ));
                }
                send_shortcut(VK_CONTROL, VK_V)
            },
        )
    }
}

fn foreground_is_external_process() -> bool {
    let Some(window) = foreground_window() else {
        return false;
    };
    let mut process_id = 0u32;
    // SAFETY: `window` is a live HWND from GetForegroundWindow and
    // `process_id` is a valid out-parameter.
    let thread_id = unsafe { GetWindowThreadProcessId(window, Some(&mut process_id)) };
    if thread_id == 0 || process_id == 0 {
        return false;
    }
    // SAFETY: GetCurrentProcessId has no preconditions.
    process_id != unsafe { GetCurrentProcessId() }
}

// ---------------------------------------------------------------------------
// Permissions
// ---------------------------------------------------------------------------

/// Windows desktop apps do not have an explicit microphone or accessibility
/// permission gate. A user can still deny microphone access in Privacy
/// Settings, which surfaces later as an audio capture error.
#[derive(Debug, Default)]
pub struct WindowsPermissionChecker;

impl WindowsPermissionChecker {
    pub fn new() -> Self {
        Self
    }
}

impl PermissionChecker for WindowsPermissionChecker {
    fn status(&self) -> EarResult<PermissionsStatus> {
        Ok(PermissionsStatus {
            microphone_granted: true,
            accessibility_granted: true,
        })
    }

    fn request(&self, _permission: PermissionKind) -> EarResult<PermissionsStatus> {
        self.status()
    }
}

// ---------------------------------------------------------------------------
// Non-activating HUD window hardening
// ---------------------------------------------------------------------------

fn hardened_ex_style(current: u32) -> u32 {
    (current | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) & !WS_EX_APPWINDOW.0
}

/// Ensure the HUD carries `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`, clear
/// `WS_EX_APPWINDOW`, and apply the change immediately.
pub fn harden_hud_styles(hwnd: HWND) -> EarResult<()> {
    if hwnd.0.is_null() {
        return Err(EarError::Platform("HUD window handle is null".to_string()));
    }

    // SAFETY: SetLastError only writes thread-local error state; clearing it
    // lets us distinguish a real GetWindowLongPtrW failure from a zero style.
    unsafe { SetLastError(ERROR_SUCCESS) };
    // SAFETY: hwnd is a live top-level HUD window supplied by Tauri;
    // GetWindowLongPtrW only reads its extended style bits.
    let current = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
    // SAFETY: GetLastError reads the thread-local error set by the call above.
    let read_error = unsafe { GetLastError() };
    if current == 0 && read_error != ERROR_SUCCESS {
        return Err(EarError::Platform(format!(
            "failed to read HUD extended styles: {}",
            win32_error(read_error.0)
        )));
    }

    let current_style = current as u32;
    let desired = hardened_ex_style(current_style);
    if desired != current_style {
        // SAFETY: SetLastError is thread-local and side-effect free.
        unsafe { SetLastError(ERROR_SUCCESS) };
        // SAFETY: we write style bits back to the same live window; `desired` is
        // derived from the style just read from that window.
        let previous = unsafe { SetWindowLongPtrW(hwnd, GWL_EXSTYLE, desired as isize) };
        // SAFETY: GetLastError reads the thread-local error set by the call above.
        let write_error = unsafe { GetLastError() };
        if previous == 0 && write_error != ERROR_SUCCESS {
            return Err(EarError::Platform(format!(
                "failed to harden HUD extended styles: {}",
                win32_error(write_error.0)
            )));
        }
        // SAFETY: FRAMECHANGED asks Windows to recalculate the non-client frame
        // after the style change. NOACTIVATE/NOMOVE/NOSIZE keep the HUD exactly
        // where it is and never steal foreground focus.
        unsafe {
            SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            )
        }
        .map_err(|error| platform_error("apply HUD window frame changes", error))?;
    }

    Ok(())
}

/// Show the HUD above other windows without activating it or moving focus.
pub fn show_hud_no_activate(hwnd: HWND) -> EarResult<()> {
    if hwnd.0.is_null() {
        return Err(EarError::Platform("HUD window handle is null".to_string()));
    }
    // SAFETY: IsWindow only reads whether the handle still identifies a window.
    if !unsafe { IsWindow(Some(hwnd)) }.as_bool() {
        return Err(EarError::Platform(
            "HUD window is no longer valid".to_string(),
        ));
    }

    harden_hud_styles(hwnd)?;

    // SAFETY: SW_SHOWNOACTIVATE shows the window with its current size and
    // position while leaving the foreground window untouched.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
    // SAFETY: re-assert topmost ordering and visibility without moving,
    // resizing, or activating the HUD.
    unsafe {
        SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
        )
    }
    .map_err(|error| platform_error("show the HUD without activation", error))?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

struct ProcessHandle(HANDLE);

impl Drop for ProcessHandle {
    fn drop(&mut self) {
        // SAFETY: the handle is owned by this struct and was returned by a
        // successful OpenProcess call, so it must be closed exactly once.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn platform_error(context: &str, error: windows::core::Error) -> EarError {
    EarError::Platform(format!("{context}: {error}"))
}

fn win32_error(code: u32) -> String {
    windows::core::Error::from_hresult(windows::core::HRESULT::from_win32(code)).to_string()
}

fn win32_error_message() -> String {
    // SAFETY: GetLastError has no preconditions and only reads thread-local
    // error state.
    let code = unsafe { GetLastError() };
    win32_error(code.0)
}

pub fn set_launch_at_login(enabled: bool) -> EarResult<()> {
    let subkey = to_wide_null(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let value_name = to_wide_null("Ear");
    let mut raw_key = HKEY::default();
    // SAFETY: opening the current user's Run registry key with KEY_SET_VALUE
    // writes only the user's own autostart entry and returns a handle owned by
    // RegKeyHandle below.
    let open_status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut raw_key,
        )
    };
    if open_status != ERROR_SUCCESS {
        return Err(EarError::Platform(format!(
            "failed to open Windows startup registry key: {}",
            win32_error(open_status.0)
        )));
    }
    let _guard = RegKeyHandle(raw_key);

    if enabled {
        let exe = std::env::current_exe().map_err(|error| {
            EarError::Platform(format!(
                "failed to resolve current executable path: {error}"
            ))
        })?;
        let data = to_wide_null(&run_registry_command(&exe));
        let bytes = unsafe {
            std::slice::from_raw_parts(
                data.as_ptr().cast::<u8>(),
                data.len() * std::mem::size_of::<u16>(),
            )
        };
        // SAFETY: `_guard.0` is a valid opened HKEY and `bytes` is a NUL-terminated UTF-16 buffer.
        let status = unsafe {
            RegSetValueExW(
                _guard.0,
                PCWSTR(value_name.as_ptr()),
                Some(0),
                REG_SZ,
                Some(bytes),
            )
        };
        if status != ERROR_SUCCESS {
            return Err(EarError::Platform(format!(
                "failed to enable Launch at Login in registry: {}",
                win32_error(status.0)
            )));
        }
    } else {
        // SAFETY: `_guard.0` is valid and `value_name` is NUL-terminated UTF-16.
        let status = unsafe { RegDeleteValueW(_guard.0, PCWSTR(value_name.as_ptr())) };
        if status != ERROR_SUCCESS && status != ERROR_FILE_NOT_FOUND {
            return Err(EarError::Platform(format!(
                "failed to disable Launch at Login in registry: {}",
                win32_error(status.0)
            )));
        }
    }
    Ok(())
}

struct RegKeyHandle(HKEY);

impl Drop for RegKeyHandle {
    fn drop(&mut self) {
        if !self.0 .0.is_null() {
            // SAFETY: `self.0` was opened via RegOpenKeyExW and is closed once.
            let _ = unsafe { RegCloseKey(self.0) };
        }
    }
}

fn to_wide_null(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn run_registry_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NullSink;

    impl HotkeyActionSink for NullSink {
        fn dispatch(&self, _action: HotkeyAction) {}
    }

    #[test]
    fn virtual_keys_map_to_hotkey_keys() {
        assert_eq!(map_virtual_key(0x20), HotkeyKey::Space);
        assert_eq!(map_virtual_key(0x1B), HotkeyKey::Escape);
        assert_eq!(map_virtual_key(0x0D), HotkeyKey::Enter);
        assert_eq!(map_virtual_key(0x09), HotkeyKey::Tab);
        assert_eq!(map_virtual_key(0x11), HotkeyKey::Control);
        assert_eq!(map_virtual_key(0x10), HotkeyKey::Shift);
        assert_eq!(map_virtual_key(0x12), HotkeyKey::Alt);
        assert_eq!(map_virtual_key(0xA2), HotkeyKey::LeftControl);
        assert_eq!(map_virtual_key(0xA3), HotkeyKey::RightControl);
        assert_eq!(map_virtual_key(0xA0), HotkeyKey::LeftShift);
        assert_eq!(map_virtual_key(0xA1), HotkeyKey::RightShift);
        assert_eq!(map_virtual_key(0xA4), HotkeyKey::LeftAlt);
        assert_eq!(map_virtual_key(0xA5), HotkeyKey::RightAlt);
        assert_eq!(map_virtual_key(0x5B), HotkeyKey::LeftMeta);
        assert_eq!(map_virtual_key(0x5C), HotkeyKey::RightMeta);
        assert_eq!(map_virtual_key(0x52), HotkeyKey::Letter('R'));
        assert_eq!(map_virtual_key(0x31), HotkeyKey::Letter('1'));
        assert_eq!(map_virtual_key(0x70), HotkeyKey::Function(1));
        assert_eq!(map_virtual_key(0x87), HotkeyKey::Function(24));
        assert_eq!(map_virtual_key(0xBA), HotkeyKey::Other(0xBA));
    }

    #[test]
    fn app_identity_uses_the_lowercase_exe_stem() {
        assert_eq!(
            app_identity_from_path(Path::new(
                r"C:\Program Files\Google\Chrome\Application\chrome.exe"
            )),
            Some(("chrome".to_string(), "chrome".to_string()))
        );
        assert_eq!(
            app_identity_from_path(Path::new(r"C:\Tools\MyTool.EXE")),
            Some(("mytool".to_string(), "MyTool".to_string()))
        );
        assert_eq!(app_identity_from_path(Path::new("")), None);
    }

    #[test]
    fn hud_style_hardening_sets_non_activation_bits() {
        let plain = 0;
        let hardened = hardened_ex_style(plain);
        assert_eq!(hardened & WS_EX_NOACTIVATE.0, WS_EX_NOACTIVATE.0);
        assert_eq!(hardened & WS_EX_TOOLWINDOW.0, WS_EX_TOOLWINDOW.0);
        assert_eq!(hardened & WS_EX_APPWINDOW.0, 0);

        let with_app_window = hardened_ex_style(WS_EX_APPWINDOW.0);
        assert_eq!(with_app_window & WS_EX_APPWINDOW.0, 0);
        assert_eq!(with_app_window, hardened);
    }

    #[test]
    fn permissions_are_granted_on_windows() {
        let checker = WindowsPermissionChecker::new();
        let status = checker.status().expect("permission status");
        assert!(status.microphone_granted);
        assert!(status.accessibility_granted);
        let requested = checker
            .request(PermissionKind::Accessibility)
            .expect("permission request");
        assert!(requested.microphone_granted);
        assert!(requested.accessibility_granted);
    }

    #[test]
    #[ignore = "installs a global low-level keyboard hook; run on an interactive desktop"]
    fn hook_installs_and_unhooks_cleanly() {
        let manager = WindowsHotkeyManager::new();
        let sink: Arc<dyn HotkeyActionSink> = Arc::new(NullSink);
        manager
            .start(&HotkeyConfig::default(), Arc::clone(&sink))
            .expect("install keyboard hook");
        manager.stop().expect("unhook keyboard hook");
        manager.stop().expect("repeated stop is a no-op");
        manager
            .start(&HotkeyConfig::default(), sink)
            .expect("reinstall keyboard hook");
        manager.stop().expect("unhook reinstalled keyboard hook");
    }

    #[test]
    #[ignore = "reads the real foreground window; run on an interactive desktop"]
    fn active_app_snapshot_has_a_stable_shape() {
        let reader = WindowsContextReader::new();
        if let Some(app) = reader.active_app().expect("read active app") {
            assert!(!app.app_id.is_empty());
            assert!(!app.app_name.is_empty());
            assert_eq!(app.app_id, app.app_id.to_ascii_lowercase());
            if let Some(title) = app.window_title {
                assert!(!title.trim().is_empty());
            }
        }
    }

    #[test]
    fn launch_at_login_registry_value_quotes_executable_path() {
        assert_eq!(
            run_registry_command(Path::new(r"C:\Program Files\Ear\ear.exe")),
            "\"C:\\Program Files\\Ear\\ear.exe\""
        );
    }
}
