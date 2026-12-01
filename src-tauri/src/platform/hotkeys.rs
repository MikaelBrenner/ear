use crate::{
    domain::{HotkeyConfig, HotkeyTriggerMode},
    error::{EarError, EarResult},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HotkeyKey {
    Space,
    Escape,
    Enter,
    Tab,
    Letter(char),
    Function(u8),
    Control,
    Shift,
    Alt,
    Meta,
    LeftControl,
    RightControl,
    LeftShift,
    RightShift,
    LeftAlt,
    RightAlt,
    LeftMeta,
    RightMeta,
    Other(u32),
}

impl HotkeyKey {
    pub fn is_modifier(self) -> bool {
        self.modifier_flags().is_some()
    }

    fn modifier_flags(self) -> Option<HotkeyModifiers> {
        let flags = match self {
            Self::Control | Self::LeftControl | Self::RightControl => HotkeyModifiers::CONTROL,
            Self::Shift | Self::LeftShift | Self::RightShift => HotkeyModifiers::SHIFT,
            Self::Alt | Self::LeftAlt | Self::RightAlt => HotkeyModifiers::ALT,
            Self::Meta | Self::LeftMeta | Self::RightMeta => HotkeyModifiers::META,
            _ => return None,
        };
        Some(HotkeyModifiers(flags))
    }

    fn matches(self, actual: Self) -> bool {
        match self {
            Self::Control => matches!(actual, Self::LeftControl | Self::RightControl),
            Self::Shift => matches!(actual, Self::LeftShift | Self::RightShift),
            Self::Alt => matches!(actual, Self::LeftAlt | Self::RightAlt),
            Self::Meta => matches!(actual, Self::LeftMeta | Self::RightMeta),
            _ => self == actual,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct HotkeyModifiers(u8);

impl HotkeyModifiers {
    const CONTROL: u8 = 1;
    const SHIFT: u8 = 2;
    const ALT: u8 = 4;
    const META: u8 = 8;

    fn contains(self, required: u8) -> bool {
        self.0 & required == required
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyChord {
    pub key: HotkeyKey,
    modifiers: u8,
}

impl HotkeyChord {
    fn matches(self, key: HotkeyKey, modifiers: HotkeyModifiers) -> bool {
        if !self.key.matches(key) {
            return false;
        }
        if self.key.is_modifier() {
            return key.modifier_flags() == Some(modifiers);
        }
        modifiers.contains(self.modifiers) && modifiers.0 == self.modifiers
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HotkeyBindingKind {
    Record,
    Cancel,
    CycleMode,
    PasteLast,
}

#[derive(Debug, Clone)]
pub struct HotkeyBindings {
    record: HotkeyChord,
    cancel: HotkeyChord,
    cycle_mode: HotkeyChord,
    paste_last: HotkeyChord,
}

impl HotkeyBindings {
    pub fn from_config(config: &HotkeyConfig) -> EarResult<Self> {
        Ok(Self {
            record: parse_chord(&config.record_key)?,
            cancel: parse_chord(&config.cancel_key)?,
            cycle_mode: parse_chord(&config.cycle_mode_key)?,
            paste_last: parse_chord(&config.paste_last_key)?,
        })
    }
}

pub fn parse_chord(value: &str) -> EarResult<HotkeyChord> {
    let mut parts = value.split('+').map(str::trim).collect::<Vec<_>>();
    if parts.is_empty() || parts.iter().any(|part| part.is_empty()) {
        return Err(EarError::Config(format!(
            "invalid empty hotkey chord '{value}'"
        )));
    }
    let key = parse_key(parts.pop().expect("non-empty chord"))?;
    let mut modifiers = 0_u8;
    for modifier in parts {
        modifiers |= match modifier.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => HotkeyModifiers::CONTROL,
            "shift" => HotkeyModifiers::SHIFT,
            "alt" | "option" => HotkeyModifiers::ALT,
            "cmd" | "command" | "meta" | "win" | "super" => HotkeyModifiers::META,
            _ => {
                return Err(EarError::Config(format!(
                    "unsupported hotkey modifier '{modifier}' in '{value}'"
                )))
            }
        };
    }
    if key.is_modifier() && modifiers != 0 {
        return Err(EarError::Config(format!(
            "a modifier key cannot also require modifiers in '{value}'"
        )));
    }
    Ok(HotkeyChord { key, modifiers })
}

fn parse_key(value: &str) -> EarResult<HotkeyKey> {
    let normalized = value.to_ascii_lowercase();
    let key = match normalized.as_str() {
        "space" | "spacebar" => HotkeyKey::Space,
        "esc" | "escape" => HotkeyKey::Escape,
        "enter" | "return" => HotkeyKey::Enter,
        "tab" => HotkeyKey::Tab,
        "ctrl" | "control" => HotkeyKey::Control,
        "shift" => HotkeyKey::Shift,
        "alt" | "option" => HotkeyKey::Alt,
        "cmd" | "command" | "meta" | "win" | "super" => HotkeyKey::Meta,
        "leftctrl" | "leftcontrol" => HotkeyKey::LeftControl,
        "rightctrl" | "rightcontrol" => HotkeyKey::RightControl,
        "leftshift" => HotkeyKey::LeftShift,
        "rightshift" => HotkeyKey::RightShift,
        "leftalt" | "leftoption" => HotkeyKey::LeftAlt,
        "rightalt" | "rightoption" | "altgr" => HotkeyKey::RightAlt,
        "leftcmd" | "leftcommand" | "leftmeta" | "leftwin" => HotkeyKey::LeftMeta,
        "rightcmd" | "rightcommand" | "rightmeta" | "rightwin" => HotkeyKey::RightMeta,
        _ => {
            if let Some(number) = normalized
                .strip_prefix('f')
                .and_then(|number| number.parse::<u8>().ok())
                .filter(|number| (1..=24).contains(number))
            {
                HotkeyKey::Function(number)
            } else if normalized.chars().count() == 1 {
                let character = normalized.chars().next().expect("single character");
                if character.is_ascii_alphanumeric() {
                    HotkeyKey::Letter(character.to_ascii_uppercase())
                } else {
                    return Err(EarError::Config(format!(
                        "unsupported hotkey key '{value}'"
                    )));
                }
            } else {
                return Err(EarError::Config(format!(
                    "unsupported hotkey key '{value}'"
                )));
            }
        }
    };
    Ok(key)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    StartRecording,
    StopRecording,
    CancelRecording,
    CycleMode,
    PasteLast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RawKeyState {
    Down,
    Up,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawKeyEvent {
    pub key: HotkeyKey,
    pub state: RawKeyState,
    pub timestamp_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeyDispatch {
    pub action: Option<HotkeyAction>,
    pub consume: bool,
}

impl HotkeyDispatch {
    const PASS: Self = Self {
        action: None,
        consume: false,
    };
}

#[derive(Debug)]
struct HotkeyStateMachine {
    trigger_mode: HotkeyTriggerMode,
    hold_threshold_ms: u64,
    recording: bool,
    record_key_down: bool,
    toggle_armed: bool,
    record_down_at_ms: u64,
    cancel_confirmation: bool,
}

impl HotkeyStateMachine {
    fn new(config: &HotkeyConfig) -> Self {
        Self {
            trigger_mode: config.trigger_mode,
            hold_threshold_ms: config.hold_threshold_ms,
            recording: false,
            record_key_down: false,
            toggle_armed: false,
            record_down_at_ms: 0,
            cancel_confirmation: false,
        }
    }

    fn record_down(&mut self, timestamp_ms: u64) -> Option<HotkeyAction> {
        if self.record_key_down {
            return None;
        }
        self.record_key_down = true;
        if !self.recording {
            self.recording = true;
            self.toggle_armed = false;
            self.cancel_confirmation = false;
            self.record_down_at_ms = timestamp_ms;
            return Some(HotkeyAction::StartRecording);
        }

        match self.trigger_mode {
            HotkeyTriggerMode::PushToTalk => None,
            HotkeyTriggerMode::Toggle => self.stop_recording(),
            HotkeyTriggerMode::Hybrid if self.toggle_armed => self.stop_recording(),
            HotkeyTriggerMode::Hybrid => None,
        }
    }

    fn record_up(&mut self, timestamp_ms: u64) -> Option<HotkeyAction> {
        if !self.record_key_down {
            return None;
        }
        self.record_key_down = false;
        if !self.recording {
            return None;
        }

        match self.trigger_mode {
            HotkeyTriggerMode::PushToTalk => self.stop_recording(),
            HotkeyTriggerMode::Toggle => None,
            HotkeyTriggerMode::Hybrid if self.toggle_armed => None,
            HotkeyTriggerMode::Hybrid => {
                if timestamp_ms.saturating_sub(self.record_down_at_ms) >= self.hold_threshold_ms {
                    self.stop_recording()
                } else {
                    self.toggle_armed = true;
                    None
                }
            }
        }
    }

    fn cancel_recording(&mut self, timestamp_ms: u64) -> Option<HotkeyAction> {
        if !self.recording {
            self.cancel_confirmation = false;
            return None;
        }
        let elapsed_ms = timestamp_ms.saturating_sub(self.record_down_at_ms);
        if elapsed_ms < 5_000 || self.cancel_confirmation {
            self.recording = false;
            self.toggle_armed = false;
            self.cancel_confirmation = false;
        } else {
            self.cancel_confirmation = true;
        }
        Some(HotkeyAction::CancelRecording)
    }

    fn stop_recording(&mut self) -> Option<HotkeyAction> {
        self.recording = false;
        self.toggle_armed = false;
        self.cancel_confirmation = false;
        Some(HotkeyAction::StopRecording)
    }
}

#[derive(Debug, Clone, Copy)]
struct PressedBinding {
    kind: HotkeyBindingKind,
    consume: bool,
}

/// Stateful chord matcher embedded directly in each OS hook/run-loop thread.
/// The callback never waits on a mutex or a pipeline operation.
#[derive(Debug)]
pub struct HotkeyEngine {
    bindings: HotkeyBindings,
    state: HotkeyStateMachine,
    modifiers: HotkeyModifiers,
    held_modifiers: Vec<HotkeyKey>,
    pressed: Vec<(HotkeyKey, PressedBinding)>,
}

impl HotkeyEngine {
    pub fn new(config: &HotkeyConfig) -> EarResult<Self> {
        Ok(Self {
            bindings: HotkeyBindings::from_config(config)?,
            state: HotkeyStateMachine::new(config),
            modifiers: HotkeyModifiers::default(),
            held_modifiers: Vec::with_capacity(8),
            pressed: Vec::with_capacity(4),
        })
    }

    /// Clear physical key state after an OS tap is disabled/re-enabled.
    /// Recording intent is preserved, but stale held/repeat state is discarded.
    pub fn release_all_pressed(&mut self) {
        self.held_modifiers.clear();
        self.pressed.clear();
        self.modifiers = HotkeyModifiers::default();
        self.state.record_key_down = false;
    }

    pub fn handle_raw(&mut self, event: RawKeyEvent) -> HotkeyDispatch {
        if event.state == RawKeyState::Down && event.key.is_modifier() {
            if !self.held_modifiers.contains(&event.key) {
                self.held_modifiers.push(event.key);
            }
            self.recompute_modifiers();
        }

        let pressed = self
            .pressed
            .iter()
            .find_map(|(key, pressed)| (*key == event.key).then_some(*pressed));

        let dispatch = match event.state {
            RawKeyState::Down => {
                let kind = pressed
                    .map(|pressed| pressed.kind)
                    .or_else(|| self.match_binding(event.key));
                if let Some(kind) = kind {
                    let action = if pressed.is_some() {
                        None
                    } else {
                        self.action_for_binding(kind, true, event.timestamp_ms)
                    };
                    let consume = !event.key.is_modifier()
                        && (kind != HotkeyBindingKind::Cancel || action.is_some());
                    if pressed.is_none() {
                        self.pressed
                            .push((event.key, PressedBinding { kind, consume }));
                    }
                    HotkeyDispatch { action, consume }
                } else {
                    HotkeyDispatch::PASS
                }
            }
            RawKeyState::Up => {
                if let Some(pressed) = pressed {
                    self.pressed.retain(|(key, _)| *key != event.key);
                    HotkeyDispatch {
                        action: self.action_for_binding(pressed.kind, false, event.timestamp_ms),
                        consume: pressed.consume,
                    }
                } else {
                    HotkeyDispatch::PASS
                }
            }
        };

        if event.state == RawKeyState::Up && event.key.is_modifier() {
            self.held_modifiers.retain(|key| *key != event.key);
            self.recompute_modifiers();
        }
        dispatch
    }

    fn recompute_modifiers(&mut self) {
        self.modifiers = self
            .held_modifiers
            .iter()
            .filter_map(|key| key.modifier_flags())
            .fold(HotkeyModifiers::default(), |mut modifiers, flags| {
                modifiers.0 |= flags.0;
                modifiers
            });
    }

    fn match_binding(&self, key: HotkeyKey) -> Option<HotkeyBindingKind> {
        [
            (self.bindings.record, HotkeyBindingKind::Record),
            (self.bindings.cancel, HotkeyBindingKind::Cancel),
            (self.bindings.cycle_mode, HotkeyBindingKind::CycleMode),
            (self.bindings.paste_last, HotkeyBindingKind::PasteLast),
        ]
        .into_iter()
        .find_map(|(chord, kind)| chord.matches(key, self.modifiers).then_some(kind))
    }

    fn action_for_binding(
        &mut self,
        binding: HotkeyBindingKind,
        down: bool,
        timestamp_ms: u64,
    ) -> Option<HotkeyAction> {
        match (binding, down) {
            (HotkeyBindingKind::Record, true) => self.state.record_down(timestamp_ms),
            (HotkeyBindingKind::Record, false) => self.state.record_up(timestamp_ms),
            (HotkeyBindingKind::Cancel, true) if self.state.recording => {
                self.state.cancel_recording(timestamp_ms)
            }
            (HotkeyBindingKind::CycleMode, true) => {
                self.state.cancel_confirmation = false;
                Some(HotkeyAction::CycleMode)
            }
            (HotkeyBindingKind::PasteLast, true) => Some(HotkeyAction::PasteLast),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(mode: HotkeyTriggerMode) -> HotkeyConfig {
        HotkeyConfig {
            trigger_mode: mode,
            hold_threshold_ms: 300,
            ..HotkeyConfig::default()
        }
    }

    fn record(engine: &mut HotkeyEngine, state: RawKeyState, timestamp_ms: u64) -> HotkeyDispatch {
        engine.handle_raw(RawKeyEvent {
            key: HotkeyKey::Space,
            state,
            timestamp_ms,
        })
    }

    fn down(engine: &mut HotkeyEngine, key: HotkeyKey, timestamp_ms: u64) -> HotkeyDispatch {
        engine.handle_raw(RawKeyEvent {
            key,
            state: RawKeyState::Down,
            timestamp_ms,
        })
    }

    fn up(engine: &mut HotkeyEngine, key: HotkeyKey, timestamp_ms: u64) -> HotkeyDispatch {
        engine.handle_raw(RawKeyEvent {
            key,
            state: RawKeyState::Up,
            timestamp_ms,
        })
    }

    #[test]
    fn hybrid_short_tap_toggles_and_second_tap_stops() {
        let mut engine = HotkeyEngine::new(&config(HotkeyTriggerMode::Hybrid)).expect("engine");
        down(&mut engine, HotkeyKey::LeftAlt, 1_000);
        assert_eq!(
            record(&mut engine, RawKeyState::Down, 1_001).action,
            Some(HotkeyAction::StartRecording)
        );
        assert_eq!(record(&mut engine, RawKeyState::Up, 1_150).action, None);
        up(&mut engine, HotkeyKey::LeftAlt, 1_151);

        down(&mut engine, HotkeyKey::LeftAlt, 2_000);
        assert_eq!(
            record(&mut engine, RawKeyState::Down, 2_001).action,
            Some(HotkeyAction::StopRecording)
        );
        assert_eq!(record(&mut engine, RawKeyState::Up, 2_010).action, None);
        up(&mut engine, HotkeyKey::LeftAlt, 2_011);
    }

    #[test]
    fn hybrid_hold_stops_on_release_at_threshold() {
        let mut engine = HotkeyEngine::new(&config(HotkeyTriggerMode::Hybrid)).expect("engine");
        down(&mut engine, HotkeyKey::LeftAlt, 100);
        record(&mut engine, RawKeyState::Down, 101);
        assert_eq!(
            record(&mut engine, RawKeyState::Up, 401).action,
            Some(HotkeyAction::StopRecording)
        );
    }

    #[test]
    fn push_to_talk_and_toggle_have_distinct_release_behavior() {
        let mut ptt = HotkeyEngine::new(&config(HotkeyTriggerMode::PushToTalk)).expect("ptt");
        down(&mut ptt, HotkeyKey::LeftAlt, 0);
        assert_eq!(
            record(&mut ptt, RawKeyState::Down, 1).action,
            Some(HotkeyAction::StartRecording)
        );
        assert_eq!(
            record(&mut ptt, RawKeyState::Up, 50).action,
            Some(HotkeyAction::StopRecording)
        );

        let mut toggle = HotkeyEngine::new(&config(HotkeyTriggerMode::Toggle)).expect("toggle");
        down(&mut toggle, HotkeyKey::LeftAlt, 0);
        record(&mut toggle, RawKeyState::Down, 1);
        assert_eq!(record(&mut toggle, RawKeyState::Up, 2).action, None);
        assert_eq!(
            record(&mut toggle, RawKeyState::Down, 500).action,
            Some(HotkeyAction::StopRecording)
        );
        assert_eq!(record(&mut toggle, RawKeyState::Up, 501).action, None);
    }

    #[test]
    fn repeated_key_down_is_deduplicated_and_exact_chord_consumed() {
        let mut engine = HotkeyEngine::new(&config(HotkeyTriggerMode::Hybrid)).expect("engine");
        down(&mut engine, HotkeyKey::LeftAlt, 0);
        let first = record(&mut engine, RawKeyState::Down, 1);
        assert!(first.consume);
        assert_eq!(first.action, Some(HotkeyAction::StartRecording));
        let repeat = record(&mut engine, RawKeyState::Down, 20);
        assert!(repeat.consume);
        assert_eq!(repeat.action, None);
        assert_eq!(
            down(&mut engine, HotkeyKey::Letter('B'), 30),
            HotkeyDispatch::PASS
        );
    }

    #[test]
    fn record_release_still_fires_if_modifier_is_released_first() {
        let mut engine = HotkeyEngine::new(&config(HotkeyTriggerMode::PushToTalk)).expect("engine");
        down(&mut engine, HotkeyKey::LeftAlt, 0);
        record(&mut engine, RawKeyState::Down, 1);
        up(&mut engine, HotkeyKey::LeftAlt, 20);
        assert_eq!(
            record(&mut engine, RawKeyState::Up, 21).action,
            Some(HotkeyAction::StopRecording)
        );
    }

    #[test]
    fn long_recording_cancel_requires_confirmation_then_resets() {
        let mut engine = HotkeyEngine::new(&config(HotkeyTriggerMode::Hybrid)).expect("engine");
        down(&mut engine, HotkeyKey::LeftAlt, 0);
        record(&mut engine, RawKeyState::Down, 1);
        record(&mut engine, RawKeyState::Up, 100);
        up(&mut engine, HotkeyKey::LeftAlt, 101);

        let first = down(&mut engine, HotkeyKey::Escape, 6_000);
        assert_eq!(first.action, Some(HotkeyAction::CancelRecording));
        assert!(first.consume);
        up(&mut engine, HotkeyKey::Escape, 6_001);
        let second = down(&mut engine, HotkeyKey::Escape, 6_100);
        assert_eq!(second.action, Some(HotkeyAction::CancelRecording));
        up(&mut engine, HotkeyKey::Escape, 6_101);
        assert_eq!(
            down(&mut engine, HotkeyKey::Escape, 6_200),
            HotkeyDispatch::PASS
        );
    }

    #[test]
    fn escape_passes_through_when_idle() {
        let mut engine = HotkeyEngine::new(&config(HotkeyTriggerMode::Hybrid)).expect("engine");
        assert_eq!(
            down(&mut engine, HotkeyKey::Escape, 1),
            HotkeyDispatch::PASS
        );
        assert_eq!(up(&mut engine, HotkeyKey::Escape, 2), HotkeyDispatch::PASS);
    }

    #[test]
    fn cancel_cycle_and_paste_have_independent_chords() {
        let mut engine = HotkeyEngine::new(&config(HotkeyTriggerMode::Hybrid)).expect("engine");
        down(&mut engine, HotkeyKey::LeftAlt, 0);
        record(&mut engine, RawKeyState::Down, 1);
        record(&mut engine, RawKeyState::Up, 2);
        up(&mut engine, HotkeyKey::LeftAlt, 3);
        assert_eq!(
            down(&mut engine, HotkeyKey::Escape, 1).action,
            Some(HotkeyAction::CancelRecording)
        );
        up(&mut engine, HotkeyKey::Escape, 2);
        down(&mut engine, HotkeyKey::LeftAlt, 3);
        assert_eq!(
            down(&mut engine, HotkeyKey::Letter('M'), 4).action,
            Some(HotkeyAction::CycleMode)
        );
        up(&mut engine, HotkeyKey::Letter('M'), 5);
        up(&mut engine, HotkeyKey::LeftAlt, 6);
        down(&mut engine, HotkeyKey::LeftAlt, 7);
        down(&mut engine, HotkeyKey::LeftShift, 8);
        assert_eq!(
            down(&mut engine, HotkeyKey::Letter('V'), 9).action,
            Some(HotkeyAction::PasteLast)
        );
    }

    #[test]
    fn single_modifier_binding_never_swallows_modifier_events() {
        let mut config = config(HotkeyTriggerMode::PushToTalk);
        config.record_key = "RightAlt".to_string();
        let mut engine = HotkeyEngine::new(&config).expect("single modifier");
        let down = down(&mut engine, HotkeyKey::RightAlt, 10);
        assert_eq!(down.action, Some(HotkeyAction::StartRecording));
        assert!(!down.consume);
        let up = up(&mut engine, HotkeyKey::RightAlt, 100);
        assert_eq!(up.action, Some(HotkeyAction::StopRecording));
        assert!(!up.consume);
    }

    #[test]
    fn equivalent_modifiers_remain_active_until_last_release() {
        let mut engine = HotkeyEngine::new(&config(HotkeyTriggerMode::PushToTalk)).expect("engine");
        down(&mut engine, HotkeyKey::LeftAlt, 0);
        down(&mut engine, HotkeyKey::RightAlt, 1);
        up(&mut engine, HotkeyKey::LeftAlt, 2);
        assert_eq!(
            record(&mut engine, RawKeyState::Down, 3).action,
            Some(HotkeyAction::StartRecording)
        );
    }

    #[test]
    fn parser_validates_and_normalizes_chords() {
        let chord = parse_chord("Alt+Shift+v").expect("parse");
        assert_eq!(chord.key, HotkeyKey::Letter('V'));
        assert_eq!(
            chord.modifiers,
            HotkeyModifiers::ALT | HotkeyModifiers::SHIFT
        );
        assert_eq!(
            parse_chord("F12").expect("function").key,
            HotkeyKey::Function(12)
        );
        assert!(parse_chord("Alt+").is_err());
        assert!(parse_chord("NotAKey").is_err());
        assert!(parse_chord("Alt+RightAlt").is_err());
    }
}
