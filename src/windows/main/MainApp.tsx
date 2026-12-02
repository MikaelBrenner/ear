import { useEffect, useState } from "react";
import {
  AudioWaveform,
  BookA,
  Cpu,
  History,
  Home,
  KeyRound,
  Settings,
  Sliders,
} from "lucide-react";
import {
  getPermissionsStatus,
  getPipelineState,
  healthCheck,
  listenAudioDeviceChanged,
  listenNavigate,
  listenPipelineState,
  listAudioDevices,
  requestPermission,
  testSoundCue,
  toggleHudPreview,
} from "@/lib/tauri";
import { useAppStore, type NavSection } from "@/stores/appStore";
import { HistoryApp } from "@/windows/main/HistoryApp";
import { ModelsApp } from "@/windows/main/ModelsApp";
import { ModesApp } from "@/windows/main/ModesApp";
import { OnboardingApp } from "@/windows/main/OnboardingApp";
import { ProvidersApp } from "@/windows/main/ProvidersApp";
import { SettingsApp } from "@/windows/main/SettingsApp";
import { VocabularyApp } from "@/windows/main/VocabularyApp";
import type { AudioDeviceInfo, PermissionKind, PermissionsStatus, SoundCue } from "@/types/ipc";

const NAV_ITEMS: { id: NavSection; label: string; icon: typeof Home; wave: string }[] = [
  { id: "home", label: "Home", icon: Home, wave: "W0 / W8" },
  { id: "modes", label: "Modes", icon: Sliders, wave: "W6" },
  { id: "models", label: "Local Models", icon: Cpu, wave: "W5" },
  { id: "providers", label: "BYOK Providers", icon: KeyRound, wave: "W4" },
  { id: "vocabulary", label: "Vocabulary", icon: BookA, wave: "W6" },
  { id: "history", label: "History", icon: History, wave: "W7" },
  { id: "settings", label: "Settings", icon: Settings, wave: "W8" },
];

export function MainApp() {
  const {
    activeSection,
    setActiveSection,
    health,
    setHealth,
    pipeline,
    setPipeline,
    settings,
    modes,
    providers,
    vocabulary,
    replacements,
    storageStatus,
    storageError,
    loadStorage,
  } = useAppStore();
  const [hudPreviewVisible, setHudPreviewVisible] = useState(false);
  const [hudPreviewError, setHudPreviewError] = useState<string | null>(null);
  const [audioDevices, setAudioDevices] = useState<AudioDeviceInfo[]>([]);
  const [activeAudioDevice, setActiveAudioDevice] = useState<string | null>(null);
  const [audioError, setAudioError] = useState<string | null>(null);
  const [cueStatus, setCueStatus] = useState<string | null>(null);
  const [permissions, setPermissions] = useState<PermissionsStatus | null>(null);
  const [permissionError, setPermissionError] = useState<string | null>(null);

  async function handleToggleHudPreview() {
    try {
      setHudPreviewVisible(await toggleHudPreview());
      setHudPreviewError(null);
    } catch (error) {
      setHudPreviewError(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleTestSoundCue(cue: SoundCue) {
    const pack = settings?.soundCuePack ?? "soft";
    const volume = settings?.soundCueVolume ?? 0.7;
    try {
      await testSoundCue(pack, cue, volume);
      setAudioError(null);
      setCueStatus(
        pack === "off"
          ? "Off pack selected; no cue played."
          : `${cue === "start" ? "Start" : "Stop"} cue queued at ${Math.round(volume * 100)}% volume.`,
      );
    } catch (error) {
      setCueStatus(null);
      setAudioError(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleRequestPermission(kind: PermissionKind) {
    try {
      setPermissions(await requestPermission(kind));
      setPermissionError(null);
    } catch (error) {
      setPermissionError(error instanceof Error ? error.message : String(error));
    }
  }

  useEffect(() => {
    document.body.classList.add("main-body");
    let unlisten: (() => void) | undefined;
    let unlistenNav: (() => void) | undefined;

    void healthCheck().then(setHealth).catch(console.error);
    void getPipelineState().then(setPipeline).catch(console.error);
    void loadStorage();
    void getPermissionsStatus()
      .then(setPermissions)
      .catch((error) => setPermissionError(error instanceof Error ? error.message : String(error)));
    void listenPipelineState(setPipeline).then((fn) => {
      unlisten = fn;
    });
    void listenNavigate((section) => {
      if (
        section === "home" ||
        section === "modes" ||
        section === "models" ||
        section === "providers" ||
        section === "vocabulary" ||
        section === "history" ||
        section === "settings"
      ) {
        setActiveSection(section);
      }
    }).then((fn) => {
      unlistenNav = fn;
    });

    return () => {
      document.body.classList.remove("main-body");
      unlisten?.();
      unlistenNav?.();
    };
  }, [setHealth, setPipeline, loadStorage, setActiveSection]);

  useEffect(() => {
    let mounted = true;
    let unlisten: (() => void) | undefined;
    void listAudioDevices()
      .then((devices) => {
        if (!mounted) return;
        setAudioDevices(devices);
        setActiveAudioDevice(devices.find((device) => device.isDefault)?.id ?? null);
        setAudioError(null);
      })
      .catch((error) => {
        if (mounted) setAudioError(error instanceof Error ? error.message : String(error));
      });
    void listenAudioDeviceChanged((event) => {
      setAudioDevices(event.availableDevices);
      setActiveAudioDevice(event.activeDevice || null);
    }).then((fn) => {
      unlisten = fn;
    });

    return () => {
      mounted = false;
      unlisten?.();
    };
  }, []);

  const currentNav = NAV_ITEMS.find((item) => item.id === activeSection) ?? NAV_ITEMS[0];

  return (
    <div className="flex h-full bg-zinc-950 text-zinc-100">
      <aside className="flex w-60 flex-col border-r border-zinc-800/80 bg-zinc-900/50 p-4">
        <div className="mb-6 flex items-center gap-2.5 px-2">
          <div className="flex h-8 w-8 items-center justify-center rounded-lg bg-indigo-500/20 text-indigo-400 ring-1 ring-indigo-500/30">
            <AudioWaveform className="h-4 w-4" />
          </div>
          <div>
            <div className="text-sm font-semibold tracking-tight">Ear</div>
            <div className="text-[11px] text-zinc-400">BYOK + Local Dictation</div>
          </div>
        </div>

        <nav className="flex-1 space-y-1">
          {NAV_ITEMS.map(({ id, label, icon: Icon }) => {
            const active = activeSection === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => setActiveSection(id)}
                className={`flex w-full items-center gap-2.5 rounded-lg px-2.5 py-2 text-sm transition-colors ${
                  active
                    ? "bg-zinc-800 text-zinc-50 font-medium"
                    : "text-zinc-400 hover:bg-zinc-900 hover:text-zinc-200"
                }`}
              >
                <Icon className="h-4 w-4 shrink-0" />
                <span>{label}</span>
              </button>
            );
          })}
        </nav>

        <div className="mt-4 rounded-lg border border-zinc-800 bg-zinc-950/80 p-3 text-xs">
          <div className="flex items-center justify-between">
            <span className="text-zinc-400">Backend</span>
            <span
              className={`inline-flex items-center gap-1.5 font-medium ${
                health?.runtime === "tauri" ? "text-emerald-400" : "text-amber-400"
              }`}
            >
              <span
                className={`h-1.5 w-1.5 rounded-full ${
                  health?.runtime === "tauri" ? "bg-emerald-400" : "bg-amber-400"
                }`}
              />
              {health ? health.runtime : "connecting..."}
            </span>
          </div>
          {health && (
            <div
              className="mt-1.5 space-y-1 text-[11px] text-zinc-500"
              data-testid="backend-health"
            >
              <div>
                Backend v{health.version} · {health.platform}/{health.arch}
              </div>
              <div className="break-words">
                Features:{" "}
                {health.enabledFeatures.length > 0
                  ? health.enabledFeatures.join(", ")
                  : "default"}
              </div>
            </div>
          )}
        </div>
      </aside>

      <main className="flex flex-1 flex-col overflow-y-auto p-8">
        <header className="mb-8 flex items-center justify-between border-b border-zinc-800/80 pb-5">
          <div>
            <h1 className="text-2xl font-semibold tracking-tight">{currentNav.label}</h1>
            <p className="mt-1 text-sm text-zinc-400">
              {activeSection === "providers" ? (
                "Manage cloud BYOK credentials, local Ollama servers, and custom OpenAI-compatible endpoints."
              ) : activeSection === "models" ? (
                "Download verified Whisper & NVIDIA Parakeet models for 100% offline local dictation."
              ) : activeSection === "modes" ? (
                "Configure Voice/LLM pipelines, prompts, context rules, and app auto-activation."
              ) : activeSection === "vocabulary" ? (
                "Manage custom STT/LLM vocabulary spellings and deterministic post-processing replacements."
              ) : activeSection === "history" ? (
                "Search dictation transcripts, inspect Raw vs Final diffs, replay audio, reprocess entries, and review BYOK spend."
              ) : activeSection === "settings" ? (
                "Configure global hotkeys, microphone cues, HUD preferences, startup behavior, and portable backups."
              ) : (
                "Local-first & BYOK desktop voice dictation across all your apps."
              )}
            </p>
          </div>
          <div className="rounded-full border border-zinc-800 bg-zinc-900 px-3 py-1 text-xs text-zinc-300">
            Pipeline: <span className="font-medium text-indigo-400">{pipeline.state}</span> · Mode:{" "}
            <span className="font-medium text-zinc-100">{pipeline.modeName}</span>
          </div>
        </header>

        {activeSection === "providers" ? (
          <ProvidersApp />
        ) : activeSection === "models" ? (
          <ModelsApp />
        ) : activeSection === "modes" ? (
          <ModesApp />
        ) : activeSection === "vocabulary" ? (
          <VocabularyApp />
        ) : activeSection === "history" ? (
          <HistoryApp />
        ) : activeSection === "settings" ? (
          <SettingsApp />
        ) : (
        <div className="space-y-6" data-testid="home-view">
          {settings && !settings.onboardingCompleted && (
            <OnboardingApp onDone={() => void loadStorage()} />
          )}
          <section className="grid max-w-4xl gap-4 sm:grid-cols-2">
            <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 sm:col-span-2">
              <div className="flex flex-wrap items-center justify-between gap-3">
                <div>
                  <h2 className="text-sm font-medium text-zinc-200">Quick Status &amp; Active Hotkeys</h2>
                  <p className="mt-1 text-xs text-zinc-400">
                    Record:{" "}
                    <code className="rounded bg-zinc-800 px-1.5 py-0.5 text-zinc-200">
                      {settings?.hotkeys.recordKey ?? "Alt+Space"}
                    </code>{" "}
                    ({settings?.hotkeys.triggerMode ?? "hybrid"}) · Cancel:{" "}
                    <code className="rounded bg-zinc-800 px-1.5 py-0.5 text-zinc-200">
                      {settings?.hotkeys.cancelKey ?? "Escape"}
                    </code>{" "}
                    · Cycle Mode:{" "}
                    <code className="rounded bg-zinc-800 px-1.5 py-0.5 text-zinc-200">
                      {settings?.hotkeys.cycleModeKey ?? "Alt+M"}
                    </code>
                  </p>
                </div>
                {settings?.onboardingCompleted && (
                  <button
                    type="button"
                    onClick={() =>
                      void useAppStore
                        .getState()
                        .updateSettings({ ...settings, onboardingCompleted: false })
                    }
                    className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-200 hover:border-indigo-400"
                    data-testid="home-open-onboarding-btn"
                  >
                    Open Setup Wizard
                  </button>
                )}
              </div>
            </div>
          <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5">
            <h2 className="text-sm font-medium text-zinc-200">Stage 1 · Speech-to-Text</h2>
            <p className="mt-1.5 text-xs leading-relaxed text-zinc-400">
              Local Whisper (`whisper.cpp`) &amp; NVIDIA Parakeet TDT (ONNX), plus BYOK OpenAI,
              Gemini Audio, and generic OpenAI-compatible endpoints.
            </p>
          </div>
          <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5">
            <h2 className="text-sm font-medium text-zinc-200">Stage 2 · LLM Post-Processing</h2>
            <p className="mt-1.5 text-xs leading-relaxed text-zinc-400">
              BYOK OpenAI, Anthropic Claude, Google Gemini, OpenAI-compatible gateways, and local
              Ollama / LM Studio servers with Modes &amp; App Auto-Activation.
            </p>
          </div>
          <div
            className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 sm:col-span-2"
            data-testid="storage-status"
          >
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <h2 className="text-sm font-medium text-zinc-200">Local Data &amp; Secret Vault</h2>
                <p className="mt-1.5 text-xs leading-relaxed text-zinc-400">
                  {storageStatus === "ready"
                    ? health?.runtime === "tauri"
                      ? "SQLite FTS5 and portable JSON initialized. API keys are write-only to the OS keyring."
                      : "Browser mock storage initialized with the same typed IPC contracts."
                    : storageStatus === "error"
                      ? "Storage initialization failed."
                      : "Initializing local storage…"}
                </p>
              </div>
              <span
                className={`rounded-full px-2.5 py-1 text-[11px] font-medium ${
                  storageStatus === "ready"
                    ? "bg-emerald-500/10 text-emerald-400"
                    : storageStatus === "error"
                      ? "bg-rose-500/10 text-rose-400"
                      : "bg-zinc-800 text-zinc-400"
                }`}
              >
                {storageStatus}
              </span>
            </div>
            {storageStatus === "ready" && (
              <div className="mt-4 space-y-3 text-xs">
                <div className="flex flex-wrap gap-2">
                  {modes.map((mode) => (
                    <span key={mode.id} className="rounded-md bg-zinc-800/80 px-2 py-1 text-zinc-300">
                      {mode.name}
                    </span>
                  ))}
                </div>
                <p className="text-zinc-500">
                  Active Mode: {settings?.activeModeId ?? "—"} · Providers: {providers.length} ·
                  Vocabulary: {vocabulary.length} · Replacements: {replacements.length}
                </p>
              </div>
            )}
            {storageError && <p className="mt-3 text-xs text-rose-400">{storageError}</p>}
          </div>
          <div
            className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 sm:col-span-2"
            data-testid="audio-engine"
          >
            <div className="flex flex-wrap items-start justify-between gap-3">
              <div>
                <h2 className="text-sm font-medium text-zinc-200">Audio Engine &amp; Sound Cues</h2>
                <p className="mt-1.5 text-xs leading-relaxed text-zinc-400">
                  16kHz mono · 250ms pre-roll · 30Hz lock-free levels · hot-plug recovery
                </p>
              </div>
              <span className="rounded-full bg-zinc-800 px-2.5 py-1 text-[11px] text-zinc-300">
                {audioDevices.length} {audioDevices.length === 1 ? "input" : "inputs"}
              </span>
            </div>
            <div className="mt-4 space-y-2 text-xs">
              <p className="text-zinc-500">
                Selection: {settings?.selectedMicId ?? "Follow System Default"} · Active:{" "}
                {activeAudioDevice ?? "Not armed"}
              </p>
              {audioDevices.length > 0 ? (
                <div className="flex flex-wrap gap-2">
                  {audioDevices.map((device) => (
                    <span
                      key={device.id}
                      className="rounded-md bg-zinc-800/80 px-2 py-1 text-zinc-300"
                    >
                      {device.name}
                      {device.isDefault ? " · Default" : ""}
                    </span>
                  ))}
                </div>
              ) : (
                <p className="text-amber-400">No microphone detected. Connect one to arm capture.</p>
              )}
              <div className="flex flex-wrap items-center gap-2 pt-1">
                <button
                  type="button"
                  onClick={() => void handleTestSoundCue("start")}
                  className="rounded-lg bg-zinc-800 px-3 py-2 text-xs font-medium text-zinc-200 transition-colors hover:bg-zinc-700"
                >
                  Preview Start Cue
                </button>
                <button
                  type="button"
                  onClick={() => void handleTestSoundCue("stop")}
                  className="rounded-lg bg-zinc-800 px-3 py-2 text-xs font-medium text-zinc-200 transition-colors hover:bg-zinc-700"
                >
                  Preview Stop Cue
                </button>
                <span className="text-[11px] text-zinc-500">
                  {settings?.soundCuePack ?? "soft"} ·{" "}
                  {Math.round((settings?.soundCueVolume ?? 0.7) * 100)}%
                </span>
              </div>
              {cueStatus && <p className="text-emerald-400">{cueStatus}</p>}
              {health?.runtime === "browser-mock" && (
                <p className="text-[11px] text-zinc-500">
                  Browser mock validates cue requests without opening audio hardware.
                </p>
              )}
            </div>
            {audioError && <p className="mt-3 text-xs text-rose-400">{audioError}</p>}
          </div>
          <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 sm:col-span-2">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div>
                <h2 className="text-sm font-medium text-zinc-200">Desktop Shell</h2>
                <p className="mt-1.5 text-xs leading-relaxed text-zinc-400">
                  Ear lives in the system tray. Closing this window hides it; use Tray → Quit to
                  exit. The HUD starts hidden and can be previewed without starting a recording.
                </p>
              </div>
              <button
                type="button"
                onClick={() => void handleToggleHudPreview()}
                disabled={health?.runtime !== "tauri"}
                title={
                  health?.runtime === "browser-mock"
                    ? "HUD preview is available in the desktop app"
                    : "Toggle the native HUD window"
                }
                className="rounded-lg bg-indigo-500 px-3 py-2 text-xs font-medium text-white transition-colors hover:bg-indigo-400 disabled:cursor-not-allowed disabled:bg-zinc-800 disabled:text-zinc-500"
              >
                {hudPreviewVisible ? "Hide HUD Preview" : "Show HUD Preview"}
              </button>
            </div>
            {permissions && (
              <div
                className="mt-4 flex flex-wrap items-center gap-x-4 gap-y-2 text-[11px] text-zinc-400"
                data-testid="permissions-status"
              >
                <span>
                  Microphone: {permissions.microphoneGranted ? "granted" : "required"}
                </span>
                <span>
                  Accessibility:{" "}
                  {health?.platform === "windows"
                    ? "not required"
                    : permissions.accessibilityGranted
                      ? "granted"
                      : "required"}
                </span>
                {health?.platform === "macos" && !permissions.microphoneGranted && (
                  <button
                    type="button"
                    onClick={() => void handleRequestPermission("microphone")}
                    className="text-indigo-300 hover:text-indigo-200"
                  >
                    Enable Microphone
                  </button>
                )}
                {health?.platform === "macos" && !permissions.accessibilityGranted && (
                  <button
                    type="button"
                    onClick={() => void handleRequestPermission("accessibility")}
                    className="text-indigo-300 hover:text-indigo-200"
                  >
                    Open Accessibility Settings
                  </button>
                )}
              </div>
            )}
            {permissionError && <p className="mt-3 text-xs text-rose-400">{permissionError}</p>}
            {health?.runtime === "browser-mock" && (
              <p className="mt-3 text-xs text-amber-400">
                Browser mock IPC is active; launch the Tauri shell to preview native windows.
              </p>
            )}
            {hudPreviewError && <p className="mt-3 text-xs text-rose-400">{hudPreviewError}</p>}
          </div>
        </section>
        </div>
        )}
      </main>
    </div>
  );
}
