pub mod dictation;

use std::time::{Duration, Instant};

pub use self::dictation::ActiveDictation;
use crate::{
    domain::{ActiveAppInfo, Mode, PipelineState, PipelineStateEvent},
    error::{EarError, EarResult},
};

pub fn resolve_mode_for_context(
    modes: &[Mode],
    default_mode_id: &str,
    active_app: Option<&ActiveAppInfo>,
) -> Option<Mode> {
    if let Some(app) = active_app {
        let target_id = app.app_id.trim();
        if !target_id.is_empty() {
            if let Some(matched) = modes.iter().find(|mode| {
                mode.activation_rules.iter().any(|rule| {
                    let rule_id = rule.app_id.trim();
                    !rule_id.is_empty() && rule_id.eq_ignore_ascii_case(target_id)
                })
            }) {
                return Some(matched.clone());
            }
        }
    }
    modes
        .iter()
        .find(|mode| mode.id == default_mode_id)
        .cloned()
}

const CANCEL_CONFIRMATION_THRESHOLD: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelDecision {
    Ignored,
    Cancelled,
    ConfirmationRequired,
}

/// Core dictation state and HUD presentation model. W4 adds provider/delivery work.
pub struct PipelineOrchestrator {
    state: PipelineState,
    active_mode_id: String,
    active_mode_name: String,
    confirm_cancel: bool,
    last_error: Option<String>,
    recording_started_at: Option<Instant>,
    active_dictation: Option<ActiveDictation>,
}

impl Default for PipelineOrchestrator {
    fn default() -> Self {
        Self::new()
    }
}

impl PipelineOrchestrator {
    pub fn new() -> Self {
        Self {
            state: PipelineState::Idle,
            active_mode_id: "message".to_string(),
            active_mode_name: "Message".to_string(),
            confirm_cancel: false,
            last_error: None,
            recording_started_at: None,
            active_dictation: None,
        }
    }

    pub fn begin_recording(
        &mut self,
        mode_id: impl Into<String>,
        mode_name: impl Into<String>,
        now: Instant,
    ) -> EarResult<()> {
        if self.state != PipelineState::Idle && self.state != PipelineState::Error {
            return Err(EarError::InvalidTransition(format!(
                "cannot start recording from {:?}",
                self.state
            )));
        }
        self.state = PipelineState::Recording;
        self.active_mode_id = mode_id.into();
        self.active_mode_name = mode_name.into();
        self.confirm_cancel = false;
        self.last_error = None;
        self.recording_started_at = Some(now);
        Ok(())
    }

    pub fn begin_dictation(&mut self, dictation: ActiveDictation, now: Instant) -> EarResult<()> {
        if self.state != PipelineState::Idle && self.state != PipelineState::Error {
            return Err(EarError::InvalidTransition(format!(
                "cannot start recording from {:?}",
                self.state
            )));
        }
        self.state = PipelineState::Recording;
        self.active_mode_id = dictation.mode.id.clone();
        self.active_mode_name = dictation.mode.name.clone();
        self.active_dictation = Some(dictation);
        self.confirm_cancel = false;
        self.last_error = None;
        self.recording_started_at = Some(now);
        Ok(())
    }

    pub fn stop_recording(&mut self) -> EarResult<Option<ActiveDictation>> {
        if self.state != PipelineState::Recording {
            return Err(EarError::InvalidTransition(format!(
                "cannot stop recording from {:?}",
                self.state
            )));
        }
        self.state = PipelineState::Transcribing;
        self.confirm_cancel = false;
        self.recording_started_at = None;
        Ok(self.active_dictation.take())
    }

    pub fn cancel_recording(&mut self, now: Instant) -> CancelDecision {
        if self.state != PipelineState::Recording {
            self.confirm_cancel = false;
            return CancelDecision::Ignored;
        }
        let elapsed = self
            .recording_started_at
            .map(|started| now.saturating_duration_since(started))
            .unwrap_or_default();
        if elapsed < CANCEL_CONFIRMATION_THRESHOLD {
            self.reset_to_idle();
            return CancelDecision::Cancelled;
        }
        if self.confirm_cancel {
            self.reset_to_idle();
            return CancelDecision::Cancelled;
        }
        self.confirm_cancel = true;
        CancelDecision::ConfirmationRequired
    }

    pub fn set_active_mode(&mut self, mode_id: impl Into<String>, mode_name: impl Into<String>) {
        self.active_mode_id = mode_id.into();
        self.active_mode_name = mode_name.into();
        self.confirm_cancel = false;
    }

    pub fn set_active_mode_definition(&mut self, mode: &Mode) {
        self.active_mode_id = mode.id.clone();
        self.active_mode_name = mode.name.clone();
        if let Some(dictation) = self.active_dictation.as_mut() {
            dictation.mode = mode.clone();
        }
        self.confirm_cancel = false;
    }

    pub fn mark_post_processing(&mut self) {
        if self.state == PipelineState::Transcribing {
            self.state = PipelineState::PostProcessing;
        }
    }

    pub fn mark_delivering(&mut self) {
        if matches!(
            self.state,
            PipelineState::Transcribing | PipelineState::PostProcessing
        ) {
            self.state = PipelineState::Delivering;
        }
    }

    pub fn mark_idle(&mut self) {
        self.reset_to_idle();
    }

    pub fn mark_error(&mut self, error: impl Into<String>) {
        self.state = PipelineState::Error;
        self.last_error = Some(error.into());
        self.confirm_cancel = false;
        self.recording_started_at = None;
        self.active_dictation = None;
    }

    pub fn snapshot(&self) -> PipelineStateEvent {
        PipelineStateEvent {
            state: self.state,
            mode_id: self.active_mode_id.clone(),
            mode_name: self.active_mode_name.clone(),
            elapsed_ms: self
                .recording_started_at
                .map(|started| started.elapsed().as_millis() as u64)
                .unwrap_or(0),
            confirm_cancel: self.confirm_cancel,
            error: self.last_error.clone(),
        }
    }

    fn reset_to_idle(&mut self) {
        self.state = PipelineState::Idle;
        self.confirm_cancel = false;
        self.last_error = None;
        self.recording_started_at = None;
        self.active_dictation = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_state_is_idle() {
        let orchestrator = PipelineOrchestrator::new();
        assert_eq!(orchestrator.snapshot().state, PipelineState::Idle);
    }

    #[test]
    fn cancel_is_immediate_below_five_seconds() {
        let now = Instant::now();
        let mut orchestrator = PipelineOrchestrator::new();
        orchestrator
            .begin_recording("message", "Message", now)
            .expect("start recording");
        assert_eq!(
            orchestrator.cancel_recording(now + Duration::from_millis(4_999)),
            CancelDecision::Cancelled
        );
        assert_eq!(orchestrator.snapshot().state, PipelineState::Idle);
        assert!(!orchestrator.snapshot().confirm_cancel);
    }

    #[test]
    fn cancel_at_five_seconds_requires_second_escape() {
        let now = Instant::now();
        let mut orchestrator = PipelineOrchestrator::new();
        orchestrator
            .begin_recording("message", "Message", now)
            .expect("start recording");
        assert_eq!(
            orchestrator.cancel_recording(now + Duration::from_secs(5)),
            CancelDecision::ConfirmationRequired
        );
        assert!(orchestrator.snapshot().confirm_cancel);
        assert_eq!(orchestrator.snapshot().state, PipelineState::Recording);
        assert_eq!(
            orchestrator.cancel_recording(now + Duration::from_secs(6)),
            CancelDecision::Cancelled
        );
        assert_eq!(orchestrator.snapshot().state, PipelineState::Idle);
    }

    #[test]
    fn active_mode_can_change_while_recording_and_clears_cancel_confirmation() {
        let now = Instant::now();
        let mut orchestrator = PipelineOrchestrator::new();
        orchestrator
            .begin_recording("message", "Message", now)
            .expect("start recording");
        let _ = orchestrator.cancel_recording(now + Duration::from_secs(5));
        orchestrator.set_active_mode("note", "Note");
        let snapshot = orchestrator.snapshot();
        assert_eq!(snapshot.mode_id, "note");
        assert_eq!(snapshot.mode_name, "Note");
        assert_eq!(snapshot.state, PipelineState::Recording);
        assert!(!snapshot.confirm_cancel);
    }

    #[test]
    fn stop_moves_recording_to_transcribing() {
        let now = Instant::now();
        let mut orchestrator = PipelineOrchestrator::new();
        orchestrator
            .begin_recording("message", "Message", now)
            .expect("start recording");
        orchestrator.stop_recording().expect("stop recording");
        let snapshot = orchestrator.snapshot();
        assert_eq!(snapshot.state, PipelineState::Transcribing);
        assert_eq!(snapshot.elapsed_ms, 0);
        assert!(orchestrator.stop_recording().is_err());
    }

    #[test]
    fn auto_activation_matches_active_app_case_insensitively_and_falls_back_to_default() {
        let mut modes = crate::storage::seeds::starter_modes();
        let super_mode = modes
            .iter_mut()
            .find(|mode| mode.id == "super")
            .expect("super mode");
        super_mode
            .activation_rules
            .push(crate::domain::ActivationRule {
                app_id: "Code".to_string(),
                display_name: "VS Code".to_string(),
            });

        let matched = resolve_mode_for_context(
            &modes,
            "message",
            Some(&ActiveAppInfo {
                app_id: "code".to_string(),
                app_name: "Code".to_string(),
                window_title: None,
            }),
        )
        .expect("matched mode");
        assert_eq!(matched.id, "super");

        let fallback = resolve_mode_for_context(
            &modes,
            "message",
            Some(&ActiveAppInfo {
                app_id: "notepad".to_string(),
                app_name: "Notepad".to_string(),
                window_title: None,
            }),
        )
        .expect("fallback mode");
        assert_eq!(fallback.id, "message");
    }
}
