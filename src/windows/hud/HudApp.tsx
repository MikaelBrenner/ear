import { useEffect, useState } from "react";
import {
  AlertCircle,
  LoaderCircle,
  Maximize2,
  Mic,
  Minimize2,
  Square,
  X,
} from "lucide-react";
import { getPipelineState, listenAudioLevel, listenPipelineState } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";

const DEFAULT_BARS = Array.from({ length: 16 }, (_, index) => 0.12 + (index % 5) * 0.05);

function formatElapsed(elapsedMs: number): string {
  const totalSeconds = Math.floor(elapsedMs / 1_000);
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return `${minutes}:${seconds.toString().padStart(2, "0")}`;
}

export function HudApp() {
  const {
    pipeline,
    setPipeline,
    modes,
    hudMiniMode,
    toggleHudMiniMode,
    setActiveMode,
    stopRecording,
    cancelRecording,
    loadStorage,
  } = useAppStore();
  const [bars, setBars] = useState<number[]>(DEFAULT_BARS);
  const [elapsedMs, setElapsedMs] = useState(pipeline.elapsedMs);
  const [busy, setBusy] = useState(false);
  const [actionError, setActionError] = useState<string | null>(null);

  useEffect(() => {
    document.body.classList.add("hud-body");
    let unlistenState: (() => void) | undefined;
    let unlistenAudio: (() => void) | undefined;

    void getPipelineState().then(setPipeline).catch(console.error);
    void loadStorage();
    void listenPipelineState(setPipeline).then((fn) => {
      unlistenState = fn;
    });
    void listenAudioLevel((event) => {
      if (event.bars.length > 0) setBars(event.bars);
    }).then((fn) => {
      unlistenAudio = fn;
    });

    return () => {
      document.body.classList.remove("hud-body");
      unlistenState?.();
      unlistenAudio?.();
    };
  }, [setPipeline, loadStorage]);

  useEffect(() => {
    const baseElapsed = pipeline.elapsedMs;
    const baseTime = Date.now();
    setElapsedMs(baseElapsed);
    if (pipeline.state !== "recording") return;
    const timer = window.setInterval(() => {
      setElapsedMs(baseElapsed + Date.now() - baseTime);
    }, 100);
    return () => window.clearInterval(timer);
  }, [pipeline.elapsedMs, pipeline.state]);

  async function runAction(action: () => Promise<void>) {
    if (busy) return;
    setBusy(true);
    setActionError(null);
    try {
      await action();
    } catch (error) {
      setActionError(error instanceof Error ? error.message : String(error));
    } finally {
      setBusy(false);
    }
  }

  function cycleMode() {
    if (modes.length === 0) return;
    const current = modes.findIndex((mode) => mode.id === pipeline.modeId);
    const next = modes[(current + 1 + modes.length) % modes.length];
    void runAction(() => setActiveMode(next.id));
  }

  const isRecording = pipeline.state === "recording";
  const isProcessing = ["transcribing", "postProcessing", "delivering"].includes(pipeline.state);
  const statusLabel =
    pipeline.state === "recording"
      ? "Listening"
      : pipeline.state === "transcribing"
        ? "Transcribing"
        : pipeline.state === "postProcessing"
          ? "Processing"
          : pipeline.state === "delivering"
            ? "Pasting"
            : pipeline.state === "error"
              ? "Error"
              : "Ready";

  return (
    <div className="flex h-full w-full items-center justify-center bg-transparent p-2">
      <div
        data-tauri-drag-region
        className={`flex items-center gap-3 border border-zinc-700/70 bg-zinc-950/95 text-zinc-100 shadow-2xl backdrop-blur-md transition-all ${
          hudMiniMode ? "rounded-full px-3 py-1.5" : "rounded-2xl px-4 py-2.5"
        } ${actionError || pipeline.error ? "ring-1 ring-rose-500/60" : ""}`}
      >
        <span
          className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-full ${
            isRecording
              ? "bg-rose-500/20 text-rose-400"
              : pipeline.state === "error"
                ? "bg-rose-500/20 text-rose-400"
                : "bg-indigo-500/20 text-indigo-400"
          }`}
          title={pipeline.error ?? actionError ?? statusLabel}
        >
          {pipeline.state === "error" ? (
            <AlertCircle className="h-4 w-4" />
          ) : isProcessing ? (
            <LoaderCircle className="h-4 w-4 animate-spin" />
          ) : (
            <Mic className="h-4 w-4" />
          )}
        </span>

        <div className="flex h-6 items-center gap-0.5" aria-label="Live audio waveform">
          {bars.map((value, index) => (
            <span
              key={index}
              className={`w-1 rounded-full transition-all duration-75 ${
                isRecording ? "bg-indigo-400" : "bg-zinc-600"
              }`}
              style={{ height: `${Math.max(15, Math.min(100, Math.round(value * 100)))}%` }}
            />
          ))}
        </div>

        {!hudMiniMode && (
          <>
            <div className="min-w-0 border-l border-zinc-800 pl-3">
              <button
                type="button"
                onClick={cycleMode}
                disabled={busy || modes.length === 0}
                title="Switch active Mode"
                className="block max-w-32 truncate rounded-md bg-zinc-800/90 px-2 py-1 text-[11px] font-medium text-zinc-200 hover:bg-zinc-700 disabled:opacity-50"
              >
                {pipeline.modeName}
              </button>
              <div className="mt-0.5 flex items-center gap-1.5 text-[10px] text-zinc-400">
                <span>{statusLabel}</span>
                {isRecording && <span className="tabular-nums">{formatElapsed(elapsedMs)}</span>}
              </div>
            </div>

            {isRecording && (
              <div className="flex items-center gap-1">
                <button
                  type="button"
                  onClick={() => void runAction(stopRecording)}
                  disabled={busy}
                  title="Stop and transcribe"
                  aria-label="Stop and transcribe"
                  className="rounded-full p-1.5 text-zinc-300 hover:bg-zinc-800 hover:text-white disabled:opacity-50"
                >
                  <Square className="h-3.5 w-3.5" />
                </button>
                <button
                  type="button"
                  onClick={() => void runAction(cancelRecording)}
                  disabled={busy}
                  title={pipeline.confirmCancel ? "Press again to discard recording" : "Cancel recording"}
                  aria-label="Cancel recording"
                  className={`rounded-full p-1.5 hover:bg-zinc-800 disabled:opacity-50 ${
                    pipeline.confirmCancel
                      ? "bg-rose-500/20 text-rose-300"
                      : "text-zinc-400 hover:text-rose-400"
                  }`}
                >
                  <X className="h-4 w-4" />
                </button>
              </div>
            )}
          </>
        )}

        <button
          type="button"
          onClick={() => void runAction(toggleHudMiniMode)}
          disabled={busy}
          title={hudMiniMode ? "Expand HUD" : "Mini HUD"}
          aria-label={hudMiniMode ? "Expand HUD" : "Mini HUD"}
          className="shrink-0 rounded-full p-1.5 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100 disabled:opacity-50"
        >
          {hudMiniMode ? <Maximize2 className="h-3.5 w-3.5" /> : <Minimize2 className="h-3.5 w-3.5" />}
        </button>

        {!hudMiniMode && (pipeline.confirmCancel || pipeline.error || actionError) && (
          <div
            className={`max-w-44 text-[10px] leading-tight ${
              pipeline.confirmCancel ? "text-amber-300" : "text-rose-300"
            }`}
            role="status"
          >
            {pipeline.confirmCancel
              ? "Press Esc again to discard"
              : (pipeline.error ?? actionError)}
          </div>
        )}
      </div>
    </div>
  );
}
