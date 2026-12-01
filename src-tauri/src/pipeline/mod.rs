use crate::domain::{PipelineState, PipelineStateEvent};

/// Core dictation pipeline state machine (fully wired in Waves 2–4).
pub struct PipelineOrchestrator {
    state: PipelineState,
    active_mode_id: String,
    active_mode_name: String,
    confirm_cancel: bool,
    last_error: Option<String>,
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
        }
    }

    pub fn snapshot(&self) -> PipelineStateEvent {
        PipelineStateEvent {
            state: self.state,
            mode_id: self.active_mode_id.clone(),
            mode_name: self.active_mode_name.clone(),
            elapsed_ms: 0,
            confirm_cancel: self.confirm_cancel,
            error: self.last_error.clone(),
        }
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
}
