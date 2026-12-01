use serde::{Deserialize, Serialize};

/// Dictation pipeline states mirrored in `src/types/ipc.ts`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PipelineState {
    Idle,
    Recording,
    Transcribing,
    PostProcessing,
    Delivering,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DictationStatus {
    Pending,
    Completed,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum HotkeyTriggerMode {
    Hybrid,
    PushToTalk,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SoundCuePack {
    Soft,
    Crisp,
    Mechanical,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SttProviderKind {
    LocalWhisper,
    LocalParakeet,
    Openai,
    Gemini,
    OpenaiCompat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LlmProviderKind {
    Openai,
    Anthropic,
    Gemini,
    Ollama,
    OpenaiCompat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EmailTone {
    Casual,
    Neutral,
    Formal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VoiceModelRef {
    pub provider_id: String,
    pub provider_kind: SttProviderKind,
    pub model_id: String,
    pub language: String,
    pub translate_to_english: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LlmModelRef {
    pub provider_id: String,
    pub provider_kind: LlmProviderKind,
    pub model_id: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModeContextSettings {
    pub use_active_app: bool,
    pub use_selected_text: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivationRule {
    pub app_id: String,
    pub display_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mode {
    pub id: String,
    pub name: String,
    pub built_in: bool,
    pub icon: String,
    pub voice_model: VoiceModelRef,
    pub llm_model: Option<LlmModelRef>,
    pub system_prompt: String,
    pub tone: Option<EmailTone>,
    pub context: ModeContextSettings,
    pub activation_rules: Vec<ActivationRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyEntry {
    pub id: String,
    pub term: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplacementRule {
    pub id: String,
    pub pattern: String,
    pub replacement: String,
    pub is_regex: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationMetrics {
    pub audio_duration_ms: u64,
    pub stt_latency_ms: u64,
    pub llm_latency_ms: u64,
    pub total_latency_ms: u64,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
    pub estimated_cost_usd: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DictationRecord {
    pub id: String,
    pub created_at: String,
    pub status: DictationStatus,
    pub mode_id: String,
    pub mode_name: String,
    pub stt_provider: String,
    pub stt_model: String,
    pub llm_provider: Option<String>,
    pub llm_model: Option<String>,
    pub active_app_name: Option<String>,
    pub active_app_id: Option<String>,
    pub selected_text: Option<String>,
    pub raw_transcript: Option<String>,
    pub final_text: Option<String>,
    pub error_message: Option<String>,
    pub audio_path: Option<String>,
    pub metrics: DictationMetrics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HotkeyConfig {
    pub record_key: String,
    pub cancel_key: String,
    pub cycle_mode_key: String,
    pub paste_last_key: String,
    pub trigger_mode: HotkeyTriggerMode,
    pub hold_threshold_ms: u64,
}

impl Default for HotkeyConfig {
    fn default() -> Self {
        Self {
            record_key: "Alt+Space".to_string(),
            cancel_key: "Escape".to_string(),
            cycle_mode_key: "Alt+M".to_string(),
            paste_last_key: "Alt+Shift+V".to_string(),
            trigger_mode: HotkeyTriggerMode::Hybrid,
            hold_threshold_ms: 300,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudConfig {
    pub mini_mode: bool,
    pub auto_close_after_paste: bool,
}

impl Default for HudConfig {
    fn default() -> Self {
        Self {
            mini_mode: false,
            auto_close_after_paste: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RetentionConfig {
    pub save_audio_files: bool,
    pub retention_days: Option<u32>,
    pub max_entries: Option<u32>,
}

impl Default for RetentionConfig {
    fn default() -> Self {
        Self {
            save_audio_files: true,
            retention_days: Some(30),
            max_entries: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub active_mode_id: String,
    pub selected_mic_id: Option<String>,
    pub sound_cue_pack: SoundCuePack,
    pub sound_cue_volume: f32,
    pub clipboard_restore_delay_ms: u64,
    pub model_idle_unload_minutes: u32,
    pub launch_at_login: bool,
    pub data_dir: Option<String>,
    pub hotkeys: HotkeyConfig,
    pub hud: HudConfig,
    pub retention: RetentionConfig,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            active_mode_id: "message".to_string(),
            selected_mic_id: None,
            sound_cue_pack: SoundCuePack::Soft,
            sound_cue_volume: 0.7,
            clipboard_restore_delay_ms: 150,
            model_idle_unload_minutes: 10,
            launch_at_login: false,
            data_dir: None,
            hotkeys: HotkeyConfig::default(),
            hud: HudConfig::default(),
            retention: RetentionConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthCheckResponse {
    pub app_name: String,
    pub version: String,
    pub platform: String,
    pub arch: String,
    pub enabled_features: Vec<String>,
    pub runtime: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PipelineStateEvent {
    pub state: PipelineState,
    pub mode_id: String,
    pub mode_name: String,
    pub elapsed_ms: u64,
    pub confirm_cancel: bool,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevelEvent {
    pub rms: f32,
    pub peak: f32,
    pub bars: Vec<f32>,
}
