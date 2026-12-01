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
  getPipelineState,
  healthCheck,
  listenPipelineState,
  toggleHudPreview,
} from "@/lib/tauri";
import { useAppStore, type NavSection } from "@/stores/appStore";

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

  async function handleToggleHudPreview() {
    try {
      setHudPreviewVisible(await toggleHudPreview());
      setHudPreviewError(null);
    } catch (error) {
      setHudPreviewError(error instanceof Error ? error.message : String(error));
    }
  }

  useEffect(() => {
    document.body.classList.add("main-body");
    let unlisten: (() => void) | undefined;

    void healthCheck().then(setHealth).catch(console.error);
    void getPipelineState().then(setPipeline).catch(console.error);
    void loadStorage();
    void listenPipelineState(setPipeline).then((fn) => {
      unlisten = fn;
    });

    return () => {
      document.body.classList.remove("main-body");
      unlisten?.();
    };
  }, [setHealth, setPipeline, loadStorage]);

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
              Scaffold ready — implementation tracked in{" "}
              <code className="rounded bg-zinc-900 px-1.5 py-0.5 text-xs text-zinc-300">
                tracker/ROADMAP.json
              </code>{" "}
              ({currentNav.wave}).
            </p>
          </div>
          <div className="rounded-full border border-zinc-800 bg-zinc-900 px-3 py-1 text-xs text-zinc-300">
            Pipeline: <span className="font-medium text-indigo-400">{pipeline.state}</span> · Mode:{" "}
            <span className="font-medium text-zinc-100">{pipeline.modeName}</span>
          </div>
        </header>

        <section className="grid max-w-3xl gap-4 sm:grid-cols-2">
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
            {health?.runtime === "browser-mock" && (
              <p className="mt-3 text-xs text-amber-400">
                Browser mock IPC is active; launch the Tauri shell to preview native windows.
              </p>
            )}
            {hudPreviewError && <p className="mt-3 text-xs text-rose-400">{hudPreviewError}</p>}
          </div>
        </section>
      </main>
    </div>
  );
}
