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
pub enum SoundCue {
    Start,
    Stop,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderKind {
    LocalWhisper,
    LocalParakeet,
    Openai,
    Anthropic,
    Gemini,
    Ollama,
    OpenaiCompat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderCapability {
    Stt,
    Llm,
}

/// Non-secret provider metadata. `hasApiKey` is runtime-only keyring status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConfig {
    pub id: String,
    pub display_name: String,
    pub kind: ProviderKind,
    pub capabilities: Vec<ProviderCapability>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    pub requires_api_key: bool,
    #[serde(default)]
    pub has_api_key: bool,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<EmailTone>,
    pub context: ModeContextSettings,
    pub activation_rules: Vec<ActivationRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VocabularyEntry {
    pub id: String,
    pub term: String,
    #[serde(skip_serializing_if = "Option::is_none")]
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_tokens: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub llm_provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub llm_model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_app_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub active_app_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selected_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub raw_transcript: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_text: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audio_path: Option<String>,
    pub metrics: DictationMetrics,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryQuery {
    #[serde(default)]
    pub query: Option<String>,
    #[serde(default)]
    pub mode_id: Option<String>,
    #[serde(default)]
    pub status: Option<DictationStatus>,
    #[serde(default = "default_history_limit")]
    pub limit: usize,
    #[serde(default)]
    pub offset: usize,
}

const fn default_history_limit() -> usize {
    50
}

impl Default for HistoryQuery {
    fn default() -> Self {
        Self {
            query: None,
            mode_id: None,
            status: None,
            limit: default_history_limit(),
            offset: 0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSummary {
    pub total_dictations: u64,
    pub completed_dictations: u64,
    pub failed_dictations: u64,
    pub average_stt_latency_ms: f64,
    pub average_llm_latency_ms: f64,
    pub total_input_tokens: u64,
    pub total_output_tokens: u64,
    pub estimated_cost_usd: f64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudMonitorPosition {
    pub monitor_key: String,
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HudConfig {
    pub mini_mode: bool,
    pub auto_close_after_paste: bool,
    #[serde(default)]
    pub positions: Vec<HudMonitorPosition>,
}

impl Default for HudConfig {
    fn default() -> Self {
        Self {
            mini_mode: false,
            auto_close_after_paste: true,
            positions: Vec::new(),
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
    #[serde(default)]
    pub onboarding_completed: bool,
    pub data_dir: Option<String>,
    #[serde(default)]
    pub models_dir: Option<String>,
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
            onboarding_completed: false,
            data_dir: None,
            models_dir: None,
            hotkeys: HotkeyConfig::default(),
            hud: HudConfig::default(),
            retention: RetentionConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionKind {
    Microphone,
    Accessibility,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PermissionsStatus {
    pub microphone_granted: bool,
    pub accessibility_granted: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveAppInfo {
    pub app_id: String,
    pub app_name: String,
    pub window_title: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderConnectionResult {
    pub provider_id: String,
    pub success: bool,
    pub latency_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioLevelEvent {
    pub rms: f32,
    pub peak: f32,
    pub bars: Vec<f32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceInfo {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioDeviceChangedEvent {
    pub active_device: String,
    pub available_devices: Vec<AudioDeviceInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LocalModelEngine {
    Whisper,
    Parakeet,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalModelInfo {
    pub id: String,
    pub display_name: String,
    pub engine: LocalModelEngine,
    pub quantization: String,
    pub disk_size_mb: u64,
    pub estimated_ram_mb: u64,
    pub languages: String,
    pub downloaded: bool,
    pub loaded: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accelerator: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelDownloadProgress {
    pub model_id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DataPathsInfo {
    pub data_dir: String,
    pub models_dir: String,
    pub database_path: String,
    pub audio_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortableBackup {
    pub schema_version: u32,
    pub exported_at: String,
    pub settings: AppSettings,
    pub modes: Vec<Mode>,
    pub providers: Vec<ProviderConfig>,
    pub vocabulary: Vec<VocabularyEntry>,
    pub replacements: Vec<ReplacementRule>,
}
