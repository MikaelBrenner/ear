/**
 * Canonical IPC types mirroring `src-tauri/src/domain/mod.rs` (`#[serde(rename_all = "camelCase")]`).
 * Keep strictly synchronized whenever domain contracts evolve.
 */

export type PipelineState =
  | "idle"
  | "recording"
  | "transcribing"
  | "postProcessing"
  | "delivering"
  | "error";

export type DictationStatus = "pending" | "completed" | "failed";

export type HotkeyTriggerMode = "hybrid" | "pushToTalk" | "toggle";

export type SoundCuePack = "soft" | "crisp" | "mechanical" | "off";

export type SoundCue = "start" | "stop";

export type SttProviderKind =
  | "localWhisper"
  | "localParakeet"
  | "openai"
  | "gemini"
  | "openaiCompat";

export type LlmProviderKind =
  | "openai"
  | "anthropic"
  | "gemini"
  | "ollama"
  | "openaiCompat";

export type EmailTone = "casual" | "neutral" | "formal";

export type ProviderKind =
  | "localWhisper"
  | "localParakeet"
  | "openai"
  | "anthropic"
  | "gemini"
  | "ollama"
  | "openaiCompat";

export type ProviderCapability = "stt" | "llm";

export interface VoiceModelRef {
  providerId: string;
  providerKind: SttProviderKind;
  modelId: string;
  /** ISO-639-1 code (e.g. "en", "pt") or "auto". */
  language: string;
  translateToEnglish: boolean;
}

export interface LlmModelRef {
  providerId: string;
  providerKind: LlmProviderKind;
  modelId: string;
}

export interface ModeContextSettings {
  useActiveApp: boolean;
  useSelectedText: boolean;
}

export interface ActivationRule {
  /** Windows executable stem (e.g. "slack") or macOS bundle ID (e.g. "com.tinyspeck.slackmacgap"). */
  appId: string;
  displayName: string;
}

export interface Mode {
  id: string;
  name: string;
  builtIn: boolean;
  icon: string;
  voiceModel: VoiceModelRef;
  llmModel: LlmModelRef | null;
  systemPrompt: string;
  tone?: EmailTone;
  context: ModeContextSettings;
  activationRules: ActivationRule[];
}

export interface ProviderConfig {
  id: string;
  displayName: string;
  kind: ProviderKind;
  capabilities: ProviderCapability[];
  baseUrl?: string;
  defaultModel?: string;
  requiresApiKey: boolean;
  /** Runtime-only keyring presence; never an API key value. */
  hasApiKey: boolean;
}

export interface ProviderConnectionResult {
  providerId: string;
  success: boolean;
  latencyMs: number;
  error?: string;
}

export interface VocabularyEntry {
  id: string;
  term: string;
  note?: string;
}

export interface ReplacementRule {
  id: string;
  pattern: string;
  replacement: string;
  isRegex: boolean;
  caseSensitive: boolean;
  wholeWord: boolean;
  enabled: boolean;
}

export interface DictationMetrics {
  audioDurationMs: number;
  sttLatencyMs: number;
  llmLatencyMs: number;
  totalLatencyMs: number;
  inputTokens?: number;
  outputTokens?: number;
  estimatedCostUsd?: number;
}

export interface DictationRecord {
  id: string;
  createdAt: string;
  status: DictationStatus;
  modeId: string;
  modeName: string;
  sttProvider: string;
  sttModel: string;
  llmProvider?: string;
  llmModel?: string;
  activeAppName?: string;
  activeAppId?: string;
  selectedText?: string;
  rawTranscript?: string;
  finalText?: string;
  errorMessage?: string;
  audioPath?: string;
  metrics: DictationMetrics;
}

export interface HistoryQuery {
  query?: string;
  modeId?: string;
  status?: DictationStatus;
  limit?: number;
  offset?: number;
}

export interface UsageSummary {
  totalDictations: number;
  completedDictations: number;
  failedDictations: number;
  averageSttLatencyMs: number;
  averageLlmLatencyMs: number;
  totalInputTokens: number;
  totalOutputTokens: number;
  estimatedCostUsd: number;
}

export interface HotkeyConfig {
  recordKey: string;
  cancelKey: string;
  cycleModeKey: string;
  pasteLastKey: string;
  triggerMode: HotkeyTriggerMode;
  holdThresholdMs: number;
}

export interface HudMonitorPosition {
  monitorKey: string;
  x: number;
  y: number;
}

export interface HudConfig {
  miniMode: boolean;
  autoCloseAfterPaste: boolean;
  positions: HudMonitorPosition[];
}

export interface RetentionConfig {
  saveAudioFiles: boolean;
  retentionDays: number | null;
  maxEntries: number | null;
}

export interface AppSettings {
  activeModeId: string;
  selectedMicId: string | null;
  soundCuePack: SoundCuePack;
  soundCueVolume: number;
  clipboardRestoreDelayMs: number;
  modelIdleUnloadMinutes: number;
  launchAtLogin: boolean;
  onboardingCompleted?: boolean;
  dataDir: string | null;
  modelsDir: string | null;
  hotkeys: HotkeyConfig;
  hud: HudConfig;
  retention: RetentionConfig;
}

export interface DataPathsInfo {
  dataDir: string;
  modelsDir: string;
  databasePath: string;
  audioDir: string;
}

export interface PortableBackup {
  schemaVersion: number;
  exportedAt: string;
  settings: AppSettings;
  modes: Mode[];
  providers: ProviderConfig[];
  vocabulary: VocabularyEntry[];
  replacements: ReplacementRule[];
}

export type PermissionKind = "microphone" | "accessibility";

export interface PermissionsStatus {
  microphoneGranted: boolean;
  accessibilityGranted: boolean;
}

export interface ActiveAppInfo {
  appId: string;
  appName: string;
  windowTitle?: string;
}

export interface HealthCheckResponse {
  appName: string;
  version: string;
  platform: string;
  arch: string;
  enabledFeatures: string[];
  runtime: "tauri" | "browser-mock";
}

export interface PipelineStateEvent {
  state: PipelineState;
  modeId: string;
  modeName: string;
  elapsedMs: number;
  confirmCancel: boolean;
  error?: string;
}

export interface AudioLevelEvent {
  rms: number;
  peak: number;
  bars: number[];
}

export interface AudioDeviceInfo {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface AudioDeviceChangedEvent {
  activeDevice: string;
  availableDevices: AudioDeviceInfo[];
}

export type LocalModelEngine = "whisper" | "parakeet";

export interface LocalModelInfo {
  id: string;
  displayName: string;
  engine: LocalModelEngine;
  quantization: string;
  diskSizeMb: number;
  estimatedRamMb: number;
  languages: string;
  downloaded: boolean;
  loaded: boolean;
  accelerator?: string;
}

export interface ModelDownloadProgress {
  modelId: string;
  downloadedBytes: number;
  totalBytes: number | null;
  status: string;
  error?: string;
}
