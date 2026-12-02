# Ear — Platform Implementation Notes (Windows + macOS)

All OS-specific logic MUST live inside `src-tauri/src/platform/` (`windows.rs` and `macos.rs`) behind the traits declared in `src-tauri/src/platform/mod.rs`.

---

## 1. Hybrid Global Hotkeys (Key Down + Key Up)

Standard `tauri-plugin-global-shortcut` uses OS APIs that struggle with single-modifier Push-to-Talk and reliable Key-Up release timing across both platforms. Ear uses dedicated low-level listeners on a background thread:

### Windows (`windows.rs`)
- Install `SetWindowsHookExW(WH_KEYBOARD_LL, ...)` on a dedicated thread running a standard Win32 `GetMessageW` pump.
- Track both `WM_KEYDOWN`/`WM_SYSKEYDOWN` and `WM_KEYUP`/`WM_SYSKEYUP` using virtual key codes (`VK_RMENU`, `VK_CONTROL`, `VK_SPACE`, etc.) and deduplicate auto-repeat key-down events.
- Never block inside the hook callback — send lightweight `RawKeyEvent` structs through a lock-free channel (`crossbeam-channel` / `std::sync::mpsc`) to the hotkey state machine.
- Return `CallNextHookEx` immediately unless consuming the exact registered chord (and NEVER swallow modifier keys that belong to other shortcuts).

### macOS (`macos.rs`)
- Use a dedicated thread running a `CFRunLoop` with `CGEventTapCreate` listening to `kCGEventKeyDown`, `kCGEventKeyUp`, and `kCGEventFlagsChanged` (needed for single-modifier triggers like Right Command / Right Option / Fn).
- **Critical Apple Silicon gotcha:** Do NOT call Carbon Text Services Manager (`TISCopyCurrentKeyboardInputSource` / key-to-string resolution) on the background thread — inspect raw `CGKeyCode` and `CGEventFlags` integers only (avoids crashes seen in stock `rdev`).
- Handle `kCGEventTapDisabledByTimeout` by re-enabling the tap immediately via `CGEventTapEnable`.
- Requires **Accessibility** permission (`AXIsProcessTrustedWithOptions`).

---

## 2. Floating Non-Activating HUD

The HUD must appear smoothly over any app (including games/IDEs/full-screen spaces) WITHOUT stealing cursor focus from the text input where the user is about to paste.

### Windows
- In `tauri.conf.json`, configure the `hud` window with:
  `"decorations": false, "transparent": true, "alwaysOnTop": true, "skipTaskbar": true, "focus": false, "visible": false`.
- On creation in Rust, verify Win32 extended styles include `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` (via `GetWindowLongPtrW` / `SetWindowLongPtrW` on `GWL_EXSTYLE`) so clicking Mini/Full or Mode buttons on the HUD still never steals foreground focus from the target window.

### macOS
- Use `tauri-nspanel` (`v2.1+`) to convert/build the `hud` window as an `NSPanel`:
  - `PanelLevel::Floating` (or `Status` level to sit above full-screen apps).
  - `.no_activate(true)`.
  - Collection behavior: `CanJoinAllSpaces | FullScreenAuxiliary | Stationary`.
  - Show with `panel.order_front_regardless()` instead of `show()` / `set_focus()`.

---

## 3. Active App Detection & Selected Text Capture

### Active App (`ContextReader::active_app`)
- **Windows:** `GetForegroundWindow()` → `GetWindowThreadProcessId()` → `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` → `QueryFullProcessImageNameW()` (extract `.exe` stem as `appId`) + `GetWindowTextW()` (`windowTitle`).
- **macOS:** `NSWorkspace.sharedWorkspace.frontmostApplication` (`bundleIdentifier` as `appId`, `localizedName` as `appName`) + optional AX focused window `kAXTitleAttribute`.

### Selected Text (`ContextReader::selected_text`)
1. **Primary (Zero Clipboard Touch):**
   - **Windows:** Windows UI Automation (`IUIAutomation::GetFocusedElement` → `TextPattern` → `GetSelection`).
   - **macOS:** Accessibility API (`AXUIElementCreateSystemWide` → `kAXFocusedUIElementAttribute` → `kAXSelectedTextAttribute`).
2. **Fallback (When Target App Doesn't Expose TextPattern/AX, e.g. Electron/Browser Canvas):**
   - Snapshot current clipboard → clear/mark sentinel → synthesize `Ctrl+C` / `Cmd+C` → wait up to `80ms` for clipboard change → read selected text → immediately restore original clipboard.
   - Entire capture is bounded by a `120ms` timeout so starting recording always feels instant.

---

## 4. Clipboard-Preserving Auto-Paste (`PasteService`)

1. Snapshot current clipboard (preserve text or image/binary formats via `arboard` / native OS pasteboard items).
2. Write `final_text` to clipboard.
3. Wait `20ms` for OS pasteboard commit.
4. Synthesize paste keystroke:
   - **Windows:** `SendInput` (`KEYBDINPUT` for `VK_CONTROL` down, `V` down, `V` up, `VK_CONTROL` up). Verify foreground window is still valid (not Ear's own HUD).
   - **macOS:** `CGEventCreateKeyboardEvent` (`kVK_ANSI_V` with `kCGEventFlagMaskCommand`).
5. Spawn delayed restore task (`settings.clipboardRestoreDelayMs`, default `150ms`) to restore the original clipboard snapshot ONLY if the clipboard still holds `final_text` (avoids clobbering if the user copied something else in the meantime).

---

## 5. Audio Hot-Plug Resilience (`audio/`)

A common Windows audio capture failure mode is audio streams stalling after Bluetooth headphones disconnect/reconnect.
- Use `cpal` on a dedicated audio controller thread.
- Subscribe to OS device notifications (Windows WASAPI `IMMNotificationClient` / macOS CoreAudio property listener, plus lightweight fallback check before each recording start).
- Always re-verify the target input device at `start_recording()`; if the explicitly chosen mic is missing, gracefully fall back to the OS default input device and emit `ear://audio-device-changed` so the UI informs the user.
- If a device disconnects *mid-recording*, finalize the audio captured so far cleanly rather than panicking or deadlocking.

---

## 6. Permissions Onboarding (macOS Focus)

| Permission | Windows | macOS |
|---|---|---|
| **Microphone** | Usually automatic for desktop Win32 apps; warn if Privacy Settings block desktop apps | Prompt via `AVCaptureDevice.requestAccessForMediaType(.audio)`; deep link `x-apple.systempreferences:com.apple.preference.security?Privacy_Microphone` |
| **Accessibility** | Not required (note: cannot paste into elevated Admin windows if Ear runs unelevated) | Required for Global Hotkeys, Selected Text, and Auto-Paste. Check via `AXIsProcessTrusted()`; deep link `x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility` |

---

## 7. Build & Toolchain Prerequisites

### Windows
- **Rust:** `winget install Rustlang.Rustup` (stable MSVC toolchain `x86_64-pc-windows-msvc`).
- **C++ Build Tools:** Visual Studio 2022 with "Desktop development with C++" workload.
- **Wave 5 (`local-whisper` / `whisper-rs`):**
  - `winget install Kitware.CMake`
  - `winget install LLVM.LLVM` (for `bindgen` / `libclang`)
  - Optional GPU build (`gpu-vulkan`): LunarG Vulkan SDK (`VULKAN_SDK` env var).

### macOS
- **Rust:** `curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh`
- **Xcode CLI Tools:** `xcode-select --install`
- **Wave 5 (`local-whisper`):** `brew install cmake` (Metal SDK ships with Xcode).
