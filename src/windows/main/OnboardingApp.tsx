import { useEffect, useState } from "react";
import { CheckCircle2, Cpu, KeyRound, Mic, ShieldCheck, Sparkles, Volume2 } from "lucide-react";
import { HotkeyRecorder } from "@/components/HotkeyRecorder";
import {
  downloadLocalModel,
  getPermissionsStatus,
  listAudioDevices,
  listLocalModels,
  listenDictationComplete,
  listenModelDownload,
  requestPermission,
  setProviderApiKey,
  startRecording,
  stopRecording,
  testProviderConnection,
  testSoundCue,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type {
  AudioDeviceInfo,
  HotkeyTriggerMode,
  LocalModelInfo,
  ModelDownloadProgress,
  PermissionKind,
  PermissionsStatus,
  ProviderConfig,
  ProviderConnectionResult,
  ProviderKind,
} from "@/types/ipc";

interface OnboardingAppProps {
  onDone: () => void;
}

const TOTAL_STEPS = 4;

const QUICK_BYOK_TEMPLATES: {
  id: string;
  displayName: string;
  kind: ProviderKind;
  capabilities: ("stt" | "llm")[];
  defaultModel: string;
  baseUrl?: string;
  requiresApiKey: boolean;
}[] = [
  {
    id: "openai",
    displayName: "OpenAI",
    kind: "openai",
    capabilities: ["stt", "llm"],
    defaultModel: "gpt-4.1-mini",
    baseUrl: "https://api.openai.com/v1",
    requiresApiKey: true,
  },
  {
    id: "gemini",
    displayName: "Google Gemini",
    kind: "gemini",
    capabilities: ["stt", "llm"],
    defaultModel: "gemini-2.5-flash",
    baseUrl: "https://generativelanguage.googleapis.com/v1beta",
    requiresApiKey: true,
  },
  {
    id: "anthropic",
    displayName: "Anthropic Claude",
    kind: "anthropic",
    capabilities: ["llm"],
    defaultModel: "claude-sonnet-4-5",
    baseUrl: "https://api.anthropic.com",
    requiresApiKey: true,
  },
  {
    id: "ollama",
    displayName: "Ollama (Local)",
    kind: "ollama",
    capabilities: ["llm"],
    defaultModel: "llama3.2:3b",
    baseUrl: "http://127.0.0.1:11434",
    requiresApiKey: false,
  },
];

export function OnboardingApp({ onDone }: OnboardingAppProps) {
  const { health, pipeline, settings, updateSettings, saveProvider } = useAppStore();
  const [step, setStep] = useState(1);
  const [busy, setBusy] = useState(false);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);

  const [permissions, setPermissions] = useState<PermissionsStatus | null>(null);
  const [devices, setDevices] = useState<AudioDeviceInfo[]>([]);
  const [selectedMicId, setSelectedMicId] = useState<string>(settings?.selectedMicId ?? "");

  const [recordKey, setRecordKey] = useState(settings?.hotkeys.recordKey ?? "Alt+Space");
  const [triggerMode, setTriggerMode] = useState<HotkeyTriggerMode>(
    settings?.hotkeys.triggerMode ?? "hybrid",
  );

  const [setupMode, setSetupMode] = useState<"local" | "byok">("local");
  const [models, setModels] = useState<LocalModelInfo[]>([]);
  const [downloads, setDownloads] = useState<Record<string, ModelDownloadProgress>>({});

  const [selectedByokId, setSelectedByokId] = useState("openai");
  const [byokBaseUrl, setByokBaseUrl] = useState("https://api.openai.com/v1");
  const [byokModel, setByokModel] = useState("gpt-4.1-mini");
  const [byokApiKey, setByokApiKey] = useState("");
  const [byokTestResult, setByokTestResult] = useState<ProviderConnectionResult | null>(null);

  const [sandboxText, setSandboxText] = useState("");
  const [sandboxRecording, setSandboxRecording] = useState(false);

  useEffect(() => {
    void getPermissionsStatus().then(setPermissions).catch(() => {});
    void listAudioDevices().then(setDevices).catch(() => {});
    void listLocalModels().then(setModels).catch(() => {});

    let unlistenDownload: (() => void) | undefined;
    let unlistenComplete: (() => void) | undefined;
    void listenModelDownload((progress) => {
      setDownloads((prev) => ({ ...prev, [progress.modelId]: progress }));
      if (progress.status === "completed") {
        void listLocalModels().then(setModels).catch(() => {});
      }
    }).then((fn) => {
      unlistenDownload = fn;
    });
    void listenDictationComplete((record) => {
      if (record.finalText || record.rawTranscript) {
        setSandboxText(record.finalText ?? record.rawTranscript ?? "");
        setStatusMessage("Live test dictation captured cleanly.");
      }
      setSandboxRecording(false);
    }).then((fn) => {
      unlistenComplete = fn;
    });

    return () => {
      unlistenDownload?.();
      unlistenComplete?.();
    };
  }, []);

  function selectByokTemplate(id: string) {
    const tpl = QUICK_BYOK_TEMPLATES.find((item) => item.id === id);
    if (!tpl) return;
    setSelectedByokId(tpl.id);
    setByokBaseUrl(tpl.baseUrl ?? "");
    setByokModel(tpl.defaultModel);
    setByokTestResult(null);
  }

  async function handleRequestPerm(kind: PermissionKind) {
    try {
      setPermissions(await requestPermission(kind));
      setErrorMessage(null);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handlePreviewCue() {
    try {
      await testSoundCue(settings?.soundCuePack ?? "soft", "start", settings?.soundCueVolume ?? 0.7);
      setErrorMessage(null);
      setStatusMessage("Played microphone cue preview.");
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleQuickDownload(modelId: string) {
    setErrorMessage(null);
    try {
      await downloadLocalModel(modelId);
      setStatusMessage(`Started download for ${modelId}.`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleSaveAndTestByok() {
    const tpl = QUICK_BYOK_TEMPLATES.find((item) => item.id === selectedByokId);
    if (!tpl) return;
    setBusy(true);
    setErrorMessage(null);
    try {
      const cfg: ProviderConfig = {
        id: tpl.id,
        displayName: tpl.displayName,
        kind: tpl.kind,
        capabilities: tpl.capabilities,
        baseUrl: byokBaseUrl.trim() || undefined,
        defaultModel: byokModel.trim() || undefined,
        requiresApiKey: tpl.requiresApiKey,
        hasApiKey: false,
      };
      await saveProvider(cfg);
      if (tpl.requiresApiKey && byokApiKey.trim()) {
        await setProviderApiKey(tpl.id, byokApiKey.trim());
        setByokApiKey("");
      }
      const result = await testProviderConnection(tpl.id);
      setByokTestResult(result);
      if (result.success) {
        setStatusMessage(`Connected to ${tpl.displayName} in ${result.latencyMs}ms.`);
      } else {
        setErrorMessage(result.error ?? `Connection check failed for ${tpl.displayName}.`);
      }
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  }

  async function handleRunSandboxTest() {
    setErrorMessage(null);
    if (health?.runtime !== "tauri") {
      setSandboxText("Testing Ear Voice Dictation: Hello from Ear!");
      setStatusMessage("Test dictation verified in browser mock sandbox.");
      return;
    }
    try {
      if (!sandboxRecording) {
        await startRecording();
        setSandboxRecording(true);
        setStatusMessage("Recording... speak briefly, then click Stop Test Recording.");
      } else {
        await stopRecording();
        setSandboxRecording(false);
      }
    } catch (error) {
      setSandboxRecording(false);
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function persistPreferencesAndFinish(markComplete: boolean) {
    if (!settings) {
      onDone();
      return;
    }
    setBusy(true);
    setErrorMessage(null);
    try {
      await updateSettings({
        ...settings,
        selectedMicId: selectedMicId || null,
        onboardingCompleted: markComplete,
        hotkeys: {
          ...settings.hotkeys,
          recordKey: recordKey.trim() || settings.hotkeys.recordKey,
          triggerMode,
        },
      });
      onDone();
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  }

  const starterModels = models.filter((model) =>
    ["whisper-tiny", "whisper-base", "parakeet-tdt-0.6b-v2-int8"].includes(model.id),
  );

  return (
    <section
      className="rounded-2xl border border-indigo-500/30 bg-zinc-900/75 p-6 shadow-xl"
      data-testid="onboarding-wizard"
    >
      <div className="flex flex-wrap items-center justify-between gap-3 border-b border-zinc-800/80 pb-4">
        <div className="flex items-center gap-2.5">
          <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-indigo-500/20 text-indigo-400">
            <Sparkles className="h-4 w-4" />
          </div>
          <div>
            <h2 className="text-base font-semibold text-zinc-100">Welcome to Ear — Quick Setup</h2>
            <p className="text-xs text-zinc-400">
              Step {step} of {TOTAL_STEPS} · Configure permissions, hotkey, speech engine, and test dictation.
            </p>
          </div>
        </div>
        <button
          type="button"
          disabled={busy}
          onClick={() => void persistPreferencesAndFinish(true)}
          className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300 hover:border-zinc-500"
          data-testid="onboarding-skip-btn"
        >
          Skip Setup
        </button>
      </div>

      {/* Stepper */}
      <div className="mt-4 grid grid-cols-4 gap-2 text-[11px]">
        {[
          { num: 1, title: "1. Mic & Permissions" },
          { num: 2, title: "2. Global Hotkey" },
          { num: 3, title: "3. Local or BYOK" },
          { num: 4, title: "4. Test Dictation" },
        ].map((item) => (
          <button
            key={item.num}
            type="button"
            onClick={() => setStep(item.num)}
            className={`rounded-lg border px-2.5 py-2 text-left font-medium transition-colors ${
              step === item.num
                ? "border-indigo-500 bg-indigo-500/15 text-indigo-200"
                : step > item.num
                  ? "border-emerald-500/40 bg-emerald-500/10 text-emerald-300"
                  : "border-zinc-800 bg-zinc-950/50 text-zinc-400"
            }`}
            data-testid={`onboarding-step-tab-${item.num}`}
          >
            {item.title}
          </button>
        ))}
      </div>

      {errorMessage && (
        <div
          className="mt-4 rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-2.5 text-xs text-rose-200"
          data-testid="onboarding-error"
        >
          {errorMessage}
        </div>
      )}
      {statusMessage && (
        <div
          className="mt-4 rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-2.5 text-xs text-emerald-200"
          data-testid="onboarding-status"
        >
          {statusMessage}
        </div>
      )}

      {/* Step Content */}
      <div className="mt-5 min-h-[220px]">
        {step === 1 && (
          <div className="space-y-4" data-testid="onboarding-step-1">
            <div className="grid gap-3 sm:grid-cols-2">
              <div className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5 text-xs">
                <div className="flex items-center justify-between">
                  <span className="inline-flex items-center gap-1.5 font-medium text-zinc-200">
                    <Mic className="h-3.5 w-3.5 text-indigo-400" />
                    Microphone Access
                  </span>
                  <span className="text-emerald-400">
                    {permissions?.microphoneGranted ? "Granted" : "Action Needed"}
                  </span>
                </div>
                {health?.platform === "macos" && !permissions?.microphoneGranted && (
                  <button
                    type="button"
                    onClick={() => void handleRequestPerm("microphone")}
                    className="mt-2 rounded bg-indigo-500 px-2.5 py-1 text-[11px] font-medium text-white"
                  >
                    Grant Microphone
                  </button>
                )}
              </div>

              <div className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5 text-xs">
                <div className="flex items-center justify-between">
                  <span className="inline-flex items-center gap-1.5 font-medium text-zinc-200">
                    <ShieldCheck className="h-3.5 w-3.5 text-indigo-400" />
                    Global Hotkey &amp; Paste
                  </span>
                  <span className="text-emerald-400">
                    {health?.platform === "windows"
                      ? "Ready (Windows)"
                      : permissions?.accessibilityGranted
                        ? "Granted"
                        : "Accessibility Needed"}
                  </span>
                </div>
                {health?.platform === "macos" && !permissions?.accessibilityGranted && (
                  <button
                    type="button"
                    onClick={() => void handleRequestPerm("accessibility")}
                    className="mt-2 rounded bg-indigo-500 px-2.5 py-1 text-[11px] font-medium text-white"
                  >
                    Open Accessibility
                  </button>
                )}
              </div>
            </div>

            <div className="grid gap-3 sm:grid-cols-[1fr_auto] sm:items-end">
              <label className="block text-xs">
                <span className="mb-1 block text-zinc-400">Preferred Microphone</span>
                <select
                  value={selectedMicId}
                  onChange={(e) => setSelectedMicId(e.target.value)}
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
                  data-testid="onboarding-mic-select"
                >
                  <option value="">Follow System Default</option>
                  {devices.map((device) => (
                    <option key={device.id} value={device.id}>
                      {device.name} {device.isDefault ? "(Default)" : ""}
                    </option>
                  ))}
                </select>
              </label>

              <button
                type="button"
                onClick={() => void handlePreviewCue()}
                className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-xs text-zinc-200 hover:border-zinc-500"
                data-testid="onboarding-cue-btn"
              >
                <Volume2 className="h-3.5 w-3.5" />
                Test Start Cue
              </button>
            </div>
          </div>
        )}

        {step === 2 && (
          <div className="space-y-4" data-testid="onboarding-step-2">
            <HotkeyRecorder
              label="Primary Dictation Hotkey"
              description="Tap to toggle or hold for Push-to-Talk"
              value={recordKey}
              onChange={setRecordKey}
              testId="onboarding-record-hotkey"
            />
            <label className="block text-xs">
              <span className="mb-1 block text-zinc-400">Trigger Behavior</span>
              <select
                value={triggerMode}
                onChange={(e) => setTriggerMode(e.target.value as HotkeyTriggerMode)}
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
                data-testid="onboarding-trigger-mode"
              >
                <option value="hybrid">Hybrid (Tap to toggle · Hold to talk) — Recommended</option>
                <option value="pushToTalk">Push-to-Talk only</option>
                <option value="toggle">Toggle only</option>
              </select>
            </label>
            <div className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-3 text-xs text-zinc-400">
              Other defaults: Cancel = <span className="font-mono text-zinc-200">Escape</span> ·
              Cycle Mode = <span className="font-mono text-zinc-200">Alt+M</span> · Paste Last ={" "}
              <span className="font-mono text-zinc-200">Alt+Shift+V</span> (customizable in Settings).
            </div>
          </div>
        )}

        {step === 3 && (
          <div className="space-y-4" data-testid="onboarding-step-3">
            <div className="flex gap-2">
              <button
                type="button"
                onClick={() => setSetupMode("local")}
                className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium ${
                  setupMode === "local"
                    ? "border-indigo-500 bg-indigo-500/20 text-indigo-200"
                    : "border-zinc-800 bg-zinc-950 text-zinc-400"
                }`}
                data-testid="onboarding-tab-local"
              >
                <Cpu className="h-3.5 w-3.5" />
                100% Offline Local Model
              </button>
              <button
                type="button"
                onClick={() => setSetupMode("byok")}
                className={`inline-flex items-center gap-1.5 rounded-lg border px-3 py-1.5 text-xs font-medium ${
                  setupMode === "byok"
                    ? "border-indigo-500 bg-indigo-500/20 text-indigo-200"
                    : "border-zinc-800 bg-zinc-950 text-zinc-400"
                }`}
                data-testid="onboarding-tab-byok"
              >
                <KeyRound className="h-3.5 w-3.5" />
                Cloud BYOK / Ollama
              </button>
            </div>

            {setupMode === "local" ? (
              <div className="grid gap-3 sm:grid-cols-3">
                {starterModels.map((model) => {
                  const dl = downloads[model.id];
                  const pct =
                    dl?.totalBytes && dl.totalBytes > 0
                      ? Math.min(100, Math.round((dl.downloadedBytes / dl.totalBytes) * 100))
                      : 0;
                  return (
                    <div
                      key={model.id}
                      className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-3 text-xs"
                    >
                      <div className="font-medium text-zinc-100">{model.displayName}</div>
                      <div className="mt-1 text-[11px] text-zinc-400">
                        {model.diskSizeMb} MB · {model.languages}
                      </div>
                      {dl && dl.status === "downloading" && (
                        <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-zinc-800">
                          <div
                            className="h-full bg-indigo-500 transition-all"
                            style={{ width: `${pct}%` }}
                          />
                        </div>
                      )}
                      <div className="mt-3">
                        {model.downloaded ? (
                          <span className="inline-flex items-center gap-1 text-[11px] text-emerald-400">
                            <CheckCircle2 className="h-3.5 w-3.5" />
                            Downloaded
                          </span>
                        ) : (
                          <button
                            type="button"
                            onClick={() => void handleQuickDownload(model.id)}
                            className="rounded bg-indigo-500 px-2.5 py-1 text-[11px] font-medium text-white hover:bg-indigo-400"
                            data-testid={`onboarding-download-${model.id}`}
                          >
                            {dl?.status === "downloading" ? `Downloading ${pct}%` : "Download"}
                          </button>
                        )}
                      </div>
                    </div>
                  );
                })}
              </div>
            ) : (
              <div className="space-y-3 rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5 text-xs">
                <div className="grid gap-3 sm:grid-cols-3">
                  <label className="block">
                    <span className="mb-1 block text-zinc-400">Provider</span>
                    <select
                      value={selectedByokId}
                      onChange={(e) => selectByokTemplate(e.target.value)}
                      className="w-full rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-100"
                      data-testid="onboarding-byok-provider"
                    >
                      {QUICK_BYOK_TEMPLATES.map((tpl) => (
                        <option key={tpl.id} value={tpl.id}>
                          {tpl.displayName}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="block">
                    <span className="mb-1 block text-zinc-400">Base URL</span>
                    <input
                      type="url"
                      value={byokBaseUrl}
                      onChange={(e) => setByokBaseUrl(e.target.value)}
                      className="w-full rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-100"
                    />
                  </label>
                  <label className="block">
                    <span className="mb-1 block text-zinc-400">Default Model</span>
                    <input
                      type="text"
                      value={byokModel}
                      onChange={(e) => setByokModel(e.target.value)}
                      className="w-full rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-zinc-100"
                    />
                  </label>
                </div>
                {selectedByokId !== "ollama" && (
                  <label className="block">
                    <span className="mb-1 block text-zinc-400">API Key (stored only in OS keyring)</span>
                    <input
                      type="password"
                      value={byokApiKey}
                      onChange={(e) => setByokApiKey(e.target.value)}
                      placeholder="Paste API key (never written to JSON/logs)..."
                      className="w-full rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-1.5 text-xs text-zinc-100"
                      data-testid="onboarding-byok-key-input"
                    />
                  </label>
                )}
                <div className="flex items-center gap-3">
                  <button
                    type="button"
                    disabled={busy}
                    onClick={() => void handleSaveAndTestByok()}
                    className="rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-400 disabled:opacity-50"
                    data-testid="onboarding-test-byok-btn"
                  >
                    Save &amp; Test Connection
                  </button>
                  {byokTestResult && (
                    <span
                      className={
                        byokTestResult.success ? "text-emerald-400" : "text-rose-400"
                      }
                    >
                      {byokTestResult.success
                        ? `Connected (${byokTestResult.latencyMs}ms)`
                        : byokTestResult.error}
                    </span>
                  )}
                </div>
              </div>
            )}
          </div>
        )}

        {step === 4 && (
          <div className="space-y-3" data-testid="onboarding-step-4">
            <p className="text-xs text-zinc-300">
              Try dictating into the sandbox box below using your hotkey ({recordKey}) or click the test control:
            </p>
            <textarea
              rows={4}
              value={sandboxText}
              onChange={(e) => setSandboxText(e.target.value)}
              placeholder="Your transcribed test sentence will appear here..."
              className="w-full rounded-xl border border-zinc-800 bg-zinc-950 p-3 text-xs text-zinc-100 outline-none focus:border-indigo-500"
              data-testid="onboarding-test-input"
            />
            <div className="flex flex-wrap items-center gap-3 text-xs">
              <button
                type="button"
                onClick={() => void handleRunSandboxTest()}
                className="rounded-lg bg-indigo-500 px-3.5 py-1.5 font-medium text-white hover:bg-indigo-400"
                data-testid="onboarding-test-dictation-btn"
              >
                {sandboxRecording
                  ? "Stop & Transcribe Test"
                  : health?.runtime === "tauri"
                    ? "Start Test Recording"
                    : "Simulate Test Dictation"}
              </button>
              <span className="text-zinc-400">
                Pipeline: <span className="text-zinc-200">{pipeline.state}</span>
              </span>
            </div>
          </div>
        )}
      </div>

      {/* Footer Navigation */}
      <div className="mt-6 flex items-center justify-between border-t border-zinc-800/80 pt-4">
        <button
          type="button"
          disabled={step === 1 || busy}
          onClick={() => setStep((prev) => Math.max(1, prev - 1))}
          className="rounded-lg border border-zinc-700 px-3.5 py-1.5 text-xs text-zinc-300 disabled:opacity-40"
          data-testid="onboarding-back-btn"
        >
          Back
        </button>

        {step < TOTAL_STEPS ? (
          <button
            type="button"
            disabled={busy}
            onClick={() => setStep((prev) => Math.min(TOTAL_STEPS, prev + 1))}
            className="rounded-lg bg-indigo-500 px-4 py-1.5 text-xs font-medium text-white hover:bg-indigo-400"
            data-testid="onboarding-next-btn"
          >
            Next
          </button>
        ) : (
          <button
            type="button"
            disabled={busy}
            onClick={() => void persistPreferencesAndFinish(true)}
            className="rounded-lg bg-emerald-500 px-4 py-1.5 text-xs font-medium text-zinc-950 hover:bg-emerald-400"
            data-testid="onboarding-finish-btn"
          >
            Finish Setup
          </button>
        )}
      </div>
    </section>
  );
}
