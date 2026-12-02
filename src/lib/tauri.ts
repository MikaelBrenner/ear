import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ActivationRule,
  AppSettings,
  AudioDeviceChangedEvent,
  AudioDeviceInfo,
  AudioLevelEvent,
  DataPathsInfo,
  DictationRecord,
  HealthCheckResponse,
  HistoryQuery,
  LocalModelInfo,
  Mode,
  ModeContextSettings,
  ModelDownloadProgress,
  PermissionKind,
  PermissionsStatus,
  PipelineStateEvent,
  PortableBackup,
  ProviderConfig,
  ProviderConnectionResult,
  ReplacementRule,
  SoundCue,
  SoundCuePack,
  UsageSummary,
  VocabularyEntry,
  VoiceModelRef,
} from "@/types/ipc";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

function copy<T>(value: T): T {
  return structuredClone(value);
}

function mockMode(
  id: string,
  name: string,
  icon: string,
  systemPrompt: string,
  context: ModeContextSettings,
  withLlm = false,
): Mode {
  return {
    id,
    name,
    builtIn: true,
    icon,
    voiceModel: {
      providerId: "local-whisper",
      providerKind: "localWhisper",
      modelId: "whisper-large-v3-turbo-q5",
      language: "auto",
      translateToEnglish: false,
    },
    llmModel: withLlm
      ? { providerId: "openai", providerKind: "openai", modelId: "gpt-4.1-mini" }
      : null,
    systemPrompt,
    ...(id === "email" ? { tone: "neutral" as const } : {}),
    context,
    activationRules: [],
  };
}

let mockPipeline: PipelineStateEvent = {
  state: "idle",
  modeId: "message",
  modeName: "Message",
  elapsedMs: 0,
  confirmCancel: false,
};

const mockStorage: {
  settings: AppSettings;
  modes: Mode[];
  providers: ProviderConfig[];
  vocabulary: VocabularyEntry[];
  replacements: ReplacementRule[];
  providerKeys: Set<string>;
} = {
  settings: {
    activeModeId: "message",
    selectedMicId: null,
    soundCuePack: "soft",
    soundCueVolume: 0.7,
    clipboardRestoreDelayMs: 150,
    modelIdleUnloadMinutes: 10,
    launchAtLogin: false,
    onboardingCompleted: false,
    dataDir: null,
    modelsDir: null,
    hotkeys: {
      recordKey: "Alt+Space",
      cancelKey: "Escape",
      cycleModeKey: "Alt+M",
      pasteLastKey: "Alt+Shift+V",
      triggerMode: "hybrid",
      holdThresholdMs: 300,
    },
    hud: { miniMode: false, autoCloseAfterPaste: true, positions: [] },
    retention: { saveAudioFiles: true, retentionDays: 30, maxEntries: null },
  },
  modes: [
    mockMode("raw-voice", "Raw Voice", "mic", "", {
      useActiveApp: false,
      useSelectedText: false,
    }),
    mockMode(
      "message",
      "Message",
      "message-circle",
      "Clean casual spoken dictation while preserving meaning.",
      { useActiveApp: true, useSelectedText: false },
    ),
    mockMode(
      "email",
      "Email",
      "mail",
      "Format polished email with greeting, paragraphs, and sign-off.",
      { useActiveApp: true, useSelectedText: false },
      true,
    ),
    mockMode(
      "note",
      "Note",
      "notebook-pen",
      "Organize spoken thoughts into concise Markdown notes.",
      { useActiveApp: false, useSelectedText: false },
      true,
    ),
    mockMode(
      "super",
      "Super",
      "sparkles",
      "Adapt to the active app and transform selected text when instructed.",
      { useActiveApp: true, useSelectedText: true },
      true,
    ),
  ],
  providers: [],
  vocabulary: [],
  replacements: [],
  providerKeys: new Set<string>(),
};

const mockLocalModels: LocalModelInfo[] = [
  {
    id: "whisper-tiny",
    displayName: "Whisper Tiny",
    engine: "whisper",
    quantization: "F16",
    diskSizeMb: 75,
    estimatedRamMb: 250,
    languages: "100+ languages",
    downloaded: false,
    loaded: false,
    accelerator: "Browser Mock",
  },
  {
    id: "whisper-base",
    displayName: "Whisper Base",
    engine: "whisper",
    quantization: "F16",
    diskSizeMb: 142,
    estimatedRamMb: 350,
    languages: "100+ languages",
    downloaded: false,
    loaded: false,
    accelerator: "Browser Mock",
  },
  {
    id: "whisper-small",
    displayName: "Whisper Small (Q5)",
    engine: "whisper",
    quantization: "Q5_1",
    diskSizeMb: 190,
    estimatedRamMb: 650,
    languages: "100+ languages",
    downloaded: false,
    loaded: false,
    accelerator: "Browser Mock",
  },
  {
    id: "whisper-medium",
    displayName: "Whisper Medium (Q5)",
    engine: "whisper",
    quantization: "Q5_0",
    diskSizeMb: 539,
    estimatedRamMb: 1400,
    languages: "100+ languages",
    downloaded: false,
    loaded: false,
    accelerator: "Browser Mock",
  },
  {
    id: "whisper-large-v3-turbo-q5",
    displayName: "Whisper Large v3 Turbo (Q5)",
    engine: "whisper",
    quantization: "Q5_0",
    diskSizeMb: 574,
    estimatedRamMb: 1500,
    languages: "100+ languages",
    downloaded: false,
    loaded: false,
    accelerator: "Browser Mock",
  },
  {
    id: "whisper-large-v3-turbo-q8",
    displayName: "Whisper Large v3 Turbo (Q8)",
    engine: "whisper",
    quantization: "Q8_0",
    diskSizeMb: 874,
    estimatedRamMb: 2000,
    languages: "100+ languages",
    downloaded: false,
    loaded: false,
    accelerator: "Browser Mock",
  },
  {
    id: "parakeet-tdt-0.6b-v2-int8",
    displayName: "NVIDIA Parakeet TDT v2 (Int8)",
    engine: "parakeet",
    quantization: "Int8 ONNX",
    diskSizeMb: 661,
    estimatedRamMb: 1100,
    languages: "English",
    downloaded: false,
    loaded: false,
    accelerator: "Browser Mock",
  },
  {
    id: "parakeet-tdt-0.6b-v3-int8",
    displayName: "NVIDIA Parakeet TDT v3 (Int8)",
    engine: "parakeet",
    quantization: "Int8 ONNX",
    diskSizeMb: 671,
    estimatedRamMb: 1200,
    languages: "25 European languages",
    downloaded: false,
    loaded: false,
    accelerator: "Browser Mock",
  },
];

const mockDownloadTimers = new Map<string, number>();
const mockDownloadBytes = new Map<string, number>();
const mockDownloadListeners = new Set<(event: ModelDownloadProgress) => void>();

function emitMockModelDownload(progress: ModelDownloadProgress) {
  for (const listener of mockDownloadListeners) {
    listener(copy(progress));
  }
}

export async function healthCheck(): Promise<HealthCheckResponse> {
  if (!isTauriRuntime()) {
    return {
      appName: "Ear",
      version: "0.1.0",
      platform: "browser",
      arch: "web",
      enabledFeatures: ["mock-ipc"],
      runtime: "browser-mock",
    };
  }
  return invoke<HealthCheckResponse>("health_check");
}

export async function toggleHudPreview(): Promise<boolean> {
  if (!isTauriRuntime()) {
    return false;
  }
  return invoke<boolean>("toggle_hud_preview");
}

export async function getPipelineState(): Promise<PipelineStateEvent> {
  if (!isTauriRuntime()) {
    return copy(mockPipeline);
  }
  return invoke<PipelineStateEvent>("get_pipeline_state");
}

export async function setActiveMode(modeId: string): Promise<PipelineStateEvent> {
  if (isTauriRuntime()) {
    return invoke<PipelineStateEvent>("set_active_mode", { modeId });
  }
  const mode = mockStorage.modes.find((item) => item.id === modeId);
  if (!mode) throw new Error(`Mode '${modeId}' does not exist`);
  mockStorage.settings.activeModeId = modeId;
  mockPipeline = { ...mockPipeline, modeId, modeName: mode.name, confirmCancel: false };
  return copy(mockPipeline);
}

export async function startRecording(): Promise<PipelineStateEvent> {
  if (isTauriRuntime()) {
    return invoke<PipelineStateEvent>("start_recording");
  }
  if (mockPipeline.state === "idle" || mockPipeline.state === "error") {
    mockPipeline = {
      ...mockPipeline,
      state: "recording",
      elapsedMs: 0,
      confirmCancel: false,
      error: undefined,
    };
  }
  return copy(mockPipeline);
}

export async function stopRecording(): Promise<PipelineStateEvent> {
  if (isTauriRuntime()) {
    return invoke<PipelineStateEvent>("stop_recording");
  }
  if (mockPipeline.state === "recording") {
    mockPipeline = { ...mockPipeline, state: "transcribing", elapsedMs: 0, confirmCancel: false };
  }
  return copy(mockPipeline);
}

export async function cancelRecording(): Promise<PipelineStateEvent> {
  if (isTauriRuntime()) {
    return invoke<PipelineStateEvent>("cancel_recording");
  }
  if (mockPipeline.state === "recording") {
    if (mockPipeline.confirmCancel) {
      mockPipeline = { ...mockPipeline, state: "idle", elapsedMs: 0, confirmCancel: false };
    } else if (mockPipeline.elapsedMs >= 5_000) {
      mockPipeline = { ...mockPipeline, confirmCancel: true };
    } else {
      mockPipeline = { ...mockPipeline, state: "idle", elapsedMs: 0, confirmCancel: false };
    }
  }
  return copy(mockPipeline);
}

export async function setHudMiniMode(miniMode: boolean): Promise<AppSettings> {
  if (isTauriRuntime()) {
    return invoke<AppSettings>("set_hud_mini_mode", { miniMode });
  }
  mockStorage.settings.hud.miniMode = miniMode;
  return copy(mockStorage.settings);
}

export async function getPermissionsStatus(): Promise<PermissionsStatus> {
  if (isTauriRuntime()) {
    return invoke<PermissionsStatus>("get_permissions_status");
  }
  return { microphoneGranted: true, accessibilityGranted: true };
}

export async function requestPermission(kind: PermissionKind): Promise<PermissionsStatus> {
  if (isTauriRuntime()) {
    return invoke<PermissionsStatus>("request_permission", { kind });
  }
  return { microphoneGranted: true, accessibilityGranted: true };
}

export async function getSettings(): Promise<AppSettings> {
  return isTauriRuntime()
    ? invoke<AppSettings>("get_settings")
    : copy(mockStorage.settings);
}

export async function updateSettings(settings: AppSettings): Promise<AppSettings> {
  if (isTauriRuntime()) {
    return invoke<AppSettings>("update_settings", { settings });
  }
  mockStorage.settings = copy(settings);
  return copy(mockStorage.settings);
}

export async function listModes(): Promise<Mode[]> {
  return isTauriRuntime() ? invoke<Mode[]>("list_modes") : copy(mockStorage.modes);
}

export async function saveMode(mode: Mode): Promise<Mode> {
  if (isTauriRuntime()) {
    return invoke<Mode>("save_mode", { mode });
  }
  const index = mockStorage.modes.findIndex((item) => item.id === mode.id);
  if (index >= 0) {
    mockStorage.modes[index] = copy(mode);
  } else {
    mockStorage.modes.push(copy(mode));
  }
  return copy(mode);
}

export async function deleteMode(modeId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("delete_mode", { modeId });
  }
  const mode = mockStorage.modes.find((item) => item.id === modeId);
  if (!mode) {
    throw new Error(`Mode '${modeId}' does not exist`);
  }
  if (mode.builtIn) {
    throw new Error("Built-in Modes can be edited but not deleted");
  }
  mockStorage.modes = mockStorage.modes.filter((item) => item.id !== modeId);
}

export async function exportModeJson(modeId: string): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("export_mode_json", { modeId });
  }
  const mode = mockStorage.modes.find((item) => item.id === modeId);
  if (!mode) {
    throw new Error(`Mode '${modeId}' does not exist`);
  }
  return JSON.stringify(mode, null, 2);
}

export async function importModeJson(json: string): Promise<Mode> {
  if (isTauriRuntime()) {
    return invoke<Mode>("import_mode_json", { json });
  }
  const parsed = JSON.parse(json) as Mode;
  const rawBase = (parsed.id || parsed.name || "imported-mode")
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_]+/g, "-")
    .replace(/^-+|-+$/g, "") || "imported-mode";
  let nextId = rawBase;
  if (mockStorage.modes.some((item) => item.id === nextId)) {
    nextId = `${rawBase}-imported`;
    let suffix = 2;
    while (mockStorage.modes.some((item) => item.id === nextId)) {
      nextId = `${rawBase}-imported-${suffix}`;
      suffix += 1;
    }
  }
  const imported: Mode = {
    ...copy(parsed),
    id: nextId,
    name: parsed.name?.trim() || "Imported Mode",
    builtIn: false,
  };
  mockStorage.modes.push(imported);
  return copy(imported);
}

export async function listRunningApps(): Promise<ActivationRule[]> {
  if (isTauriRuntime()) {
    return invoke<ActivationRule[]>("list_running_apps");
  }
  return [
    { appId: "code", displayName: "Visual Studio Code" },
    { appId: "slack", displayName: "Slack" },
    { appId: "chrome", displayName: "Google Chrome" },
    { appId: "outlook", displayName: "Microsoft Outlook" },
  ];
}

export async function listProviders(): Promise<ProviderConfig[]> {
  if (isTauriRuntime()) {
    return invoke<ProviderConfig[]>("list_providers");
  }
  return mockStorage.providers.map((provider) => ({
    ...copy(provider),
    hasApiKey: mockStorage.providerKeys.has(provider.id),
  }));
}

export async function saveProvider(provider: ProviderConfig): Promise<ProviderConfig> {
  if (isTauriRuntime()) {
    return invoke<ProviderConfig>("save_provider", { provider });
  }
  const persisted = { ...copy(provider), hasApiKey: false };
  const index = mockStorage.providers.findIndex((item) => item.id === provider.id);
  if (index >= 0) {
    mockStorage.providers[index] = persisted;
  } else {
    mockStorage.providers.push(persisted);
  }
  return { ...copy(persisted), hasApiKey: mockStorage.providerKeys.has(provider.id) };
}

export async function setProviderApiKey(providerId: string, apiKey: string): Promise<void> {
  if (!apiKey.trim()) {
    throw new Error("API key must not be empty");
  }
  if (isTauriRuntime()) {
    return invoke<void>("set_provider_api_key", { providerId, apiKey });
  }
  // Browser mocks intentionally retain only presence, never the key value.
  mockStorage.providerKeys.add(providerId);
}

export async function deleteProviderApiKey(providerId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("delete_provider_api_key", { providerId });
  }
  mockStorage.providerKeys.delete(providerId);
}

export async function hasProviderApiKey(providerId: string): Promise<boolean> {
  return isTauriRuntime()
    ? invoke<boolean>("has_provider_api_key", { providerId })
    : mockStorage.providerKeys.has(providerId);
}

export async function testProviderConnection(
  providerId: string,
): Promise<ProviderConnectionResult> {
  if (isTauriRuntime()) {
    return invoke<ProviderConnectionResult>("test_provider_connection", { providerId });
  }
  const provider = mockStorage.providers.find((item) => item.id === providerId);
  if (!provider) {
    return {
      providerId,
      success: false,
      latencyMs: 1,
      error: "provider is not configured",
    };
  }
  if (provider.requiresApiKey && !mockStorage.providerKeys.has(providerId)) {
    return {
      providerId,
      success: false,
      latencyMs: 2,
      error: `an API key is required for provider '${providerId}'`,
    };
  }
  if (provider.kind === "openaiCompat" && !provider.baseUrl?.trim()) {
    return {
      providerId,
      success: false,
      latencyMs: 2,
      error: `a base URL is required for custom provider '${providerId}'`,
    };
  }
  if (provider.kind === "openaiCompat" && !provider.defaultModel?.trim()) {
    return {
      providerId,
      success: false,
      latencyMs: 2,
      error: "a default model is required for a custom provider",
    };
  }
  return {
    providerId,
    success: true,
    latencyMs: 14,
  };
}

export async function discoverOllamaModels(baseUrl?: string): Promise<string[]> {
  const normalizedBaseUrl = baseUrl?.trim() ? baseUrl.trim() : null;
  if (isTauriRuntime()) {
    return invoke<string[]>("discover_ollama_models", { baseUrl: normalizedBaseUrl });
  }
  return ["qwen2.5:3b", "llama3.2:3b"];
}

export async function pasteLastTranscription(): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("paste_last_transcription");
  }
}

export async function listVocabulary(): Promise<VocabularyEntry[]> {
  return isTauriRuntime()
    ? invoke<VocabularyEntry[]>("list_vocabulary")
    : copy(mockStorage.vocabulary);
}

export async function saveVocabulary(entries: VocabularyEntry[]): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("save_vocabulary", { entries });
  }
  mockStorage.vocabulary = copy(entries);
}

export async function listReplacements(): Promise<ReplacementRule[]> {
  return isTauriRuntime()
    ? invoke<ReplacementRule[]>("list_replacements")
    : copy(mockStorage.replacements);
}

export async function saveReplacements(rules: ReplacementRule[]): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("save_replacements", { rules });
  }
  mockStorage.replacements = copy(rules);
}

export async function previewReplacements(
  text: string,
  rules: ReplacementRule[],
): Promise<string> {
  if (isTauriRuntime()) {
    return invoke<string>("preview_replacements", { text, rules });
  }
  let output = text;
  const isWordChar = (ch: string | undefined) => Boolean(ch && /[\p{L}\p{N}_]/u.test(ch));
  for (const rule of rules) {
    if (!rule.enabled || !rule.pattern) continue;
    const escaped = rule.pattern.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    const source = rule.isRegex ? rule.pattern : escaped;
    const flags = rule.caseSensitive ? "gu" : "giu";
    let re: RegExp;
    try {
      re = new RegExp(source, flags);
    } catch (error) {
      throw new Error(
        `invalid replacement regex '${rule.id}': ${error instanceof Error ? error.message : String(error)}`,
      );
    }
    let next = "";
    let cursor = 0;
    for (const match of output.matchAll(re)) {
      const idx = match.index ?? 0;
      const full = match[0];
      if (full.length === 0) continue;
      if (rule.wholeWord) {
        const prev = idx > 0 ? output[idx - 1] : undefined;
        const after = idx + full.length < output.length ? output[idx + full.length] : undefined;
        if (isWordChar(prev) || isWordChar(after)) continue;
      }
      next += output.slice(cursor, idx);
      if (rule.isRegex) {
        next += rule.replacement.replace(/\$(\d+)/g, (_, g: string) => match[Number(g)] ?? "");
      } else {
        next += rule.replacement;
      }
      cursor = idx + full.length;
    }
    output = next + output.slice(cursor);
  }
  return output;
}

export async function listAudioDevices(): Promise<AudioDeviceInfo[]> {
  if (isTauriRuntime()) {
    return invoke<AudioDeviceInfo[]>("list_audio_devices");
  }
  return [
    {
      id: "browser-default-microphone",
      name: "Browser Mock Microphone",
      isDefault: true,
    },
  ];
}

export async function testSoundCue(
  pack: SoundCuePack,
  cue: SoundCue,
  volume: number,
): Promise<void> {
  if (!Number.isFinite(volume) || volume < 0 || volume > 1) {
    throw new Error("Sound cue volume must be a finite value between 0 and 1");
  }
  if (isTauriRuntime()) {
    return invoke<void>("test_sound_cue", { pack, cue, volume });
  }
  // Browser mocks validate and accept the request without opening audio hardware.
}

export async function loadStorageSnapshot() {
  const [settings, modes, providers, vocabulary, replacements] = await Promise.all([
    getSettings(),
    listModes(),
    listProviders(),
    listVocabulary(),
    listReplacements(),
  ]);
  return { settings, modes, providers, vocabulary, replacements };
}

export async function listenPipelineState(
  handler: (event: PipelineStateEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<PipelineStateEvent>("ear://pipeline-state", (e) => handler(e.payload));
}

export async function listenAudioLevel(
  handler: (event: AudioLevelEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<AudioLevelEvent>("ear://audio-level", (e) => handler(e.payload));
}

export async function listenAudioDeviceChanged(
  handler: (event: AudioDeviceChangedEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<AudioDeviceChangedEvent>("ear://audio-device-changed", (e) =>
    handler(e.payload),
  );
}

export async function listLocalModels(): Promise<LocalModelInfo[]> {
  if (isTauriRuntime()) {
    return invoke<LocalModelInfo[]>("list_local_models");
  }
  return copy(mockLocalModels);
}

export async function downloadLocalModel(modelId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("download_local_model", { modelId });
  }
  const model = mockLocalModels.find((item) => item.id === modelId);
  if (!model) {
    throw new Error(`unknown local model '${modelId}'`);
  }
  if (mockDownloadTimers.has(modelId)) {
    throw new Error(`model '${modelId}' is already downloading`);
  }
  const totalBytes = model.diskSizeMb * 1_000_000;
  let currentBytes = mockDownloadBytes.get(modelId) ?? 0;
  emitMockModelDownload({
    modelId,
    downloadedBytes: currentBytes,
    totalBytes,
    status: "downloading",
  });
  const timer = window.setInterval(() => {
    currentBytes = Math.min(totalBytes, currentBytes + Math.ceil(totalBytes / 4));
    mockDownloadBytes.set(modelId, currentBytes);
    if (currentBytes < totalBytes) {
      emitMockModelDownload({
        modelId,
        downloadedBytes: currentBytes,
        totalBytes,
        status: "downloading",
      });
      return;
    }
    window.clearInterval(timer);
    mockDownloadTimers.delete(modelId);
    mockDownloadBytes.delete(modelId);
    emitMockModelDownload({
      modelId,
      downloadedBytes: totalBytes,
      totalBytes,
      status: "verifying",
    });
    model.downloaded = true;
    emitMockModelDownload({
      modelId,
      downloadedBytes: totalBytes,
      totalBytes,
      status: "completed",
    });
  }, 110);
  mockDownloadTimers.set(modelId, timer);
}

export async function cancelModelDownload(modelId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("cancel_model_download", { modelId });
  }
  const timer = mockDownloadTimers.get(modelId);
  if (timer !== undefined) {
    window.clearInterval(timer);
    mockDownloadTimers.delete(modelId);
  }
  const model = mockLocalModels.find((item) => item.id === modelId);
  emitMockModelDownload({
    modelId,
    downloadedBytes: mockDownloadBytes.get(modelId) ?? 0,
    totalBytes: model ? model.diskSizeMb * 1_000_000 : null,
    status: "cancelled",
  });
}

export async function deleteLocalModel(modelId: string): Promise<void> {
  if (isTauriRuntime()) {
    return invoke<void>("delete_local_model", { modelId });
  }
  await cancelModelDownload(modelId);
  mockDownloadBytes.delete(modelId);
  const model = mockLocalModels.find((item) => item.id === modelId);
  if (model) {
    model.downloaded = false;
    model.loaded = false;
  }
}

export async function unloadLoadedModels(): Promise<boolean> {
  if (isTauriRuntime()) {
    return invoke<boolean>("unload_loaded_models");
  }
  let unloaded = false;
  for (const model of mockLocalModels) {
    if (model.loaded) {
      model.loaded = false;
      unloaded = true;
    }
  }
  return unloaded;
}

export async function listenModelDownload(
  handler: (event: ModelDownloadProgress) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    mockDownloadListeners.add(handler);
    return () => {
      mockDownloadListeners.delete(handler);
    };
  }
  return listen<ModelDownloadProgress>("ear://model-download", (e) => handler(e.payload));
}

export async function listenDictationComplete(
  handler: (event: DictationRecord) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<DictationRecord>("ear://dictation-complete", (e) => handler(e.payload));
}

function createMockWavBase64(frequencyHz = 440, durationMs = 350): string {
  const sampleRate = 16_000;
  const numSamples = Math.floor((sampleRate * durationMs) / 1000);
  const dataSize = numSamples * 2;
  const buffer = new ArrayBuffer(44 + dataSize);
  const view = new DataView(buffer);
  const writeAscii = (offset: number, text: string) => {
    for (let i = 0; i < text.length; i += 1) {
      view.setUint8(offset + i, text.charCodeAt(i));
    }
  };
  writeAscii(0, "RIFF");
  view.setUint32(4, 36 + dataSize, true);
  writeAscii(8, "WAVE");
  writeAscii(12, "fmt ");
  view.setUint32(16, 16, true);
  view.setUint16(20, 1, true);
  view.setUint16(22, 1, true);
  view.setUint32(24, sampleRate, true);
  view.setUint32(28, sampleRate * 2, true);
  view.setUint16(32, 2, true);
  view.setUint16(34, 16, true);
  writeAscii(36, "data");
  view.setUint32(40, dataSize, true);
  for (let i = 0; i < numSamples; i += 1) {
    const t = i / sampleRate;
    const envelope = Math.min(1, i / 400, (numSamples - i) / 400);
    const sample = Math.sin(2 * Math.PI * frequencyHz * t) * 0.25 * envelope;
    view.setInt16(44 + i * 2, Math.round(sample * 32767), true);
  }
  const bytes = new Uint8Array(buffer);
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

let mockHistory: DictationRecord[] = [
  {
    id: "hist-email-1",
    createdAt: "2026-12-01T18:20:00Z",
    status: "completed",
    modeId: "email",
    modeName: "Email",
    sttProvider: "local-whisper",
    sttModel: "whisper-large-v3-turbo-q5",
    llmProvider: "openai",
    llmModel: "gpt-4.1-mini",
    activeAppName: "Microsoft Outlook",
    activeAppId: "outlook",
    rawTranscript: "hey team please send the quarterly metrics by friday thanks",
    finalText:
      "Hi team,\n\nCould you please send over the quarterly metrics by Friday?\n\nThanks!",
    audioPath: "mock://audio/hist-email-1.wav",
    metrics: {
      audioDurationMs: 4200,
      sttLatencyMs: 620,
      llmLatencyMs: 410,
      totalLatencyMs: 1120,
      inputTokens: 84,
      outputTokens: 21,
      estimatedCostUsd: 0.0001,
    },
  },
  {
    id: "hist-msg-2",
    createdAt: "2026-12-01T17:05:00Z",
    status: "completed",
    modeId: "message",
    modeName: "Message",
    sttProvider: "local-parakeet",
    sttModel: "parakeet-tdt-0.6b-v2-int8",
    activeAppName: "Slack",
    activeAppId: "slack",
    rawTranscript: "looks good shipping the pull request now",
    finalText: "Looks good, shipping the pull request now.",
    audioPath: "mock://audio/hist-msg-2.wav",
    metrics: {
      audioDurationMs: 2800,
      sttLatencyMs: 290,
      llmLatencyMs: 0,
      totalLatencyMs: 310,
      estimatedCostUsd: 0,
    },
  },
  {
    id: "hist-failed-3",
    createdAt: "2026-12-01T16:12:00Z",
    status: "failed",
    modeId: "note",
    modeName: "Note",
    sttProvider: "local-whisper",
    sttModel: "whisper-base",
    llmProvider: "openai",
    llmModel: "gpt-4.1-mini",
    activeAppName: "Notion",
    activeAppId: "notion",
    rawTranscript: "action item migrate database index and test rollback",
    errorMessage: "an API key is required for provider 'openai'",
    audioPath: "mock://audio/hist-failed-3.wav",
    metrics: {
      audioDurationMs: 3600,
      sttLatencyMs: 410,
      llmLatencyMs: 0,
      totalLatencyMs: 420,
    },
  },
];

export async function queryHistory(query: HistoryQuery = {}): Promise<DictationRecord[]> {
  if (isTauriRuntime()) {
    return invoke<DictationRecord[]>("query_history", { query });
  }
  const needle = query.query?.trim().toLowerCase() ?? "";
  const filtered = mockHistory
    .filter((record) => {
      if (query.modeId && record.modeId !== query.modeId) return false;
      if (query.status && record.status !== query.status) return false;
      if (needle) {
        const hay = [
          record.rawTranscript ?? "",
          record.finalText ?? "",
          record.modeName,
          record.activeAppName ?? "",
        ]
          .join(" ")
          .toLowerCase();
        if (!hay.includes(needle)) return false;
      }
      return true;
    })
    .sort((a, b) => Date.parse(b.createdAt) - Date.parse(a.createdAt));
  const offset = query.offset ?? 0;
  const limit = query.limit ?? 50;
  return copy(filtered.slice(offset, offset + limit));
}

export async function getDictation(recordId: string): Promise<DictationRecord | null> {
  if (isTauriRuntime()) {
    return invoke<DictationRecord | null>("get_dictation", { recordId });
  }
  const found = mockHistory.find((item) => item.id === recordId);
  return found ? copy(found) : null;
}

export async function reprocessDictation(
  recordId: string,
  overrideVoiceModel?: VoiceModelRef | null,
  overrideModeId?: string | null,
): Promise<DictationRecord> {
  if (isTauriRuntime()) {
    return invoke<DictationRecord>("reprocess_dictation", {
      recordId,
      overrideVoiceModel: overrideVoiceModel ?? null,
      overrideModeId: overrideModeId ?? null,
    });
  }
  const index = mockHistory.findIndex((item) => item.id === recordId);
  if (index === -1) {
    throw new Error(`dictation '${recordId}' does not exist`);
  }
  const existing = copy(mockHistory[index]);
  const targetMode =
    (overrideModeId
      ? mockStorage.modes.find((mode) => mode.id === overrideModeId)
      : mockStorage.modes.find((mode) => mode.id === existing.modeId)) ?? null;
  if (overrideModeId && !targetMode) {
    throw new Error(`Mode '${overrideModeId}' does not exist`);
  }

  let raw = existing.rawTranscript ?? "";
  let sttProvider = existing.sttProvider;
  let sttModel = existing.sttModel;
  let sttLatencyMs = existing.metrics.sttLatencyMs;

  if (overrideVoiceModel || !raw.trim()) {
    if (!existing.audioPath) {
      throw new Error("saved WAV audio is unavailable for this dictation");
    }
    const voice = overrideVoiceModel ?? targetMode?.voiceModel;
    if (voice) {
      sttProvider = voice.providerId;
      sttModel = voice.modelId;
    }
    raw = raw.trim() || "retranscribed spoken audio sample";
    sttLatencyMs = 380;
  }

  const transformed =
    targetMode?.id === "email"
      ? `Hi,\n\n${raw.charAt(0).toUpperCase()}${raw.slice(1)}.\n\nBest,`
      : targetMode?.id === "note"
        ? `- ${raw.charAt(0).toUpperCase()}${raw.slice(1)}`
        : `${raw.charAt(0).toUpperCase()}${raw.slice(1)}.`;

  const finalText = (await previewReplacements(transformed, mockStorage.replacements)).trim();
  const hasLlm = Boolean(targetMode?.llmModel);
  const updated: DictationRecord = {
    ...existing,
    status: "completed",
    modeId: targetMode?.id ?? existing.modeId,
    modeName: targetMode?.name ?? existing.modeName,
    sttProvider,
    sttModel,
    llmProvider: targetMode?.llmModel?.providerId,
    llmModel: targetMode?.llmModel?.modelId,
    rawTranscript: raw,
    finalText,
    errorMessage: undefined,
    metrics: {
      ...existing.metrics,
      sttLatencyMs,
      llmLatencyMs: hasLlm ? 320 : 0,
      totalLatencyMs: sttLatencyMs + (hasLlm ? 320 : 0) + 15,
      inputTokens: hasLlm ? 64 : undefined,
      outputTokens: hasLlm ? 18 : undefined,
      estimatedCostUsd: hasLlm ? 0.0001 : 0,
    },
  };
  mockHistory[index] = updated;
  return copy(updated);
}

export async function deleteDictation(recordId: string): Promise<boolean> {
  if (isTauriRuntime()) {
    return invoke<boolean>("delete_dictation", { recordId });
  }
  const before = mockHistory.length;
  mockHistory = mockHistory.filter((item) => item.id !== recordId);
  return mockHistory.length < before;
}

export async function clearHistory(): Promise<number> {
  if (isTauriRuntime()) {
    return invoke<number>("clear_history");
  }
  const count = mockHistory.length;
  mockHistory = [];
  return count;
}

export async function purgeAudioFilesOnly(): Promise<number> {
  if (isTauriRuntime()) {
    return invoke<number>("purge_audio_files_only");
  }
  let count = 0;
  mockHistory = mockHistory.map((item) => {
    if (item.audioPath) {
      count += 1;
      const next = { ...item };
      delete next.audioPath;
      return next;
    }
    return item;
  });
  return count;
}

export async function runRetentionPurge(): Promise<number> {
  if (isTauriRuntime()) {
    return invoke<number>("run_retention_purge");
  }
  const { retentionDays, maxEntries } = mockStorage.settings.retention;
  const now = Date.now();
  const keptByAge =
    retentionDays == null
      ? mockHistory
      : mockHistory.filter(
          (item) => now - Date.parse(item.createdAt) <= retentionDays * 86_400_000,
        );
  const kept =
    maxEntries == null
      ? keptByAge
      : keptByAge
          .slice()
          .sort((a, b) => Date.parse(b.createdAt) - Date.parse(a.createdAt))
          .slice(0, maxEntries);
  const removed = mockHistory.length - kept.length;
  mockHistory = kept;
  return removed;
}

export async function getUsageSummary(): Promise<UsageSummary> {
  if (isTauriRuntime()) {
    return invoke<UsageSummary>("get_usage_summary");
  }
  const totalDictations = mockHistory.length;
  const completedDictations = mockHistory.filter((item) => item.status === "completed").length;
  const failedDictations = mockHistory.filter((item) => item.status === "failed").length;
  const averageSttLatencyMs =
    totalDictations === 0
      ? 0
      : mockHistory.reduce((acc, item) => acc + item.metrics.sttLatencyMs, 0) / totalDictations;
  const averageLlmLatencyMs =
    totalDictations === 0
      ? 0
      : mockHistory.reduce((acc, item) => acc + item.metrics.llmLatencyMs, 0) / totalDictations;
  const totalInputTokens = mockHistory.reduce(
    (acc, item) => acc + (item.metrics.inputTokens ?? 0),
    0,
  );
  const totalOutputTokens = mockHistory.reduce(
    (acc, item) => acc + (item.metrics.outputTokens ?? 0),
    0,
  );
  const estimatedCostUsd = mockHistory.reduce(
    (acc, item) => acc + (item.metrics.estimatedCostUsd ?? 0),
    0,
  );
  return {
    totalDictations,
    completedDictations,
    failedDictations,
    averageSttLatencyMs,
    averageLlmLatencyMs,
    totalInputTokens,
    totalOutputTokens,
    estimatedCostUsd,
  };
}

export async function readAudioBase64(recordId: string): Promise<string | null> {
  if (isTauriRuntime()) {
    return invoke<string | null>("read_audio_base64", { recordId });
  }
  const found = mockHistory.find((item) => item.id === recordId);
  if (!found?.audioPath) {
    return null;
  }
  return createMockWavBase64();
}

export async function getDataPaths(): Promise<DataPathsInfo> {
  if (isTauriRuntime()) {
    return invoke<DataPathsInfo>("get_data_paths");
  }
  return {
    dataDir: "browser-mock://data",
    modelsDir: mockStorage.settings.modelsDir || "browser-mock://data/models",
    databasePath: "browser-mock://data/history.sqlite",
    audioDir: "browser-mock://data/audio",
  };
}

export async function exportPortableBackup(): Promise<PortableBackup> {
  if (isTauriRuntime()) {
    return invoke<PortableBackup>("export_portable_backup");
  }
  return {
    schemaVersion: 1,
    exportedAt: new Date().toISOString(),
    settings: copy(mockStorage.settings),
    modes: copy(mockStorage.modes),
    providers: mockStorage.providers.map((provider) => ({
      ...copy(provider),
      hasApiKey: false,
    })),
    vocabulary: copy(mockStorage.vocabulary),
    replacements: copy(mockStorage.replacements),
  };
}

export async function importPortableBackup(backup: PortableBackup): Promise<AppSettings> {
  if (isTauriRuntime()) {
    return invoke<AppSettings>("import_portable_backup", { backup });
  }
  if (backup.schemaVersion !== 1) {
    throw new Error(`unsupported portable backup schema version ${backup.schemaVersion}`);
  }
  mockStorage.modes = copy(backup.modes);
  mockStorage.providers = backup.providers.map((provider) => ({
    ...copy(provider),
    hasApiKey: mockStorage.providerKeys.has(provider.id),
  }));
  mockStorage.vocabulary = copy(backup.vocabulary);
  mockStorage.replacements = copy(backup.replacements);
  mockStorage.settings = copy(backup.settings);
  mockPipeline = {
    ...mockPipeline,
    modeId: mockStorage.settings.activeModeId,
    modeName:
      mockStorage.modes.find((mode) => mode.id === mockStorage.settings.activeModeId)?.name ??
      mockStorage.settings.activeModeId,
  };
  return copy(mockStorage.settings);
}

export async function listenNavigate(handler: (section: string) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<string>("ear://navigate", (e) => handler(e.payload));
}
