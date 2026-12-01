import { useEffect, useState } from "react";
import { Maximize2, Minimize2, Mic, X } from "lucide-react";
import { getPipelineState, listenAudioLevel, listenPipelineState } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";

const DEFAULT_BARS = [0.15, 0.25, 0.35, 0.2, 0.4, 0.3, 0.2, 0.15];

export function HudApp() {
  const { pipeline, setPipeline, hudMiniMode, toggleHudMiniMode } = useAppStore();
  const [bars, setBars] = useState<number[]>(DEFAULT_BARS);

  useEffect(() => {
    document.body.classList.add("hud-body");
    let unlistenState: (() => void) | undefined;
    let unlistenAudio: (() => void) | undefined;

    void getPipelineState().then(setPipeline).catch(console.error);
    void listenPipelineState(setPipeline).then((fn) => {
      unlistenState = fn;
    });
    void listenAudioLevel((evt) => {
      if (evt.bars.length > 0) setBars(evt.bars);
    }).then((fn) => {
      unlistenAudio = fn;
    });

    return () => {
      document.body.classList.remove("hud-body");
      unlistenState?.();
      unlistenAudio?.();
    };
  }, [setPipeline]);

  return (
    <div className="flex h-full w-full items-center justify-center bg-transparent p-2">
      <div
        data-tauri-drag-region
        className={`flex items-center gap-3 rounded-full border border-zinc-700/70 bg-zinc-950/90 text-zinc-100 shadow-2xl backdrop-blur-md transition-all ${
          hudMiniMode ? "px-3 py-1.5" : "px-4 py-2.5"
        }`}
      >
        <span
          className={`flex h-6 w-6 items-center justify-center rounded-full ${
            pipeline.state === "recording"
              ? "bg-rose-500/20 text-rose-400"
              : "bg-indigo-500/20 text-indigo-400"
          }`}
        >
          <Mic className="h-3.5 w-3.5" />
        </span>

        <div className="flex h-5 items-center gap-0.5" aria-label="Audio waveform">
          {bars.map((val, idx) => (
            <span
              key={idx}
              className="w-1 rounded-full bg-indigo-400 transition-all duration-75"
              style={{ height: `${Math.max(20, Math.min(100, Math.round(val * 100)))}%` }}
            />
          ))}
        </div>

        {!hudMiniMode && (
          <span className="max-w-28 truncate rounded-full bg-zinc-800/90 px-2 py-0.5 text-[11px] font-medium text-zinc-200">
            {pipeline.modeName}
          </span>
        )}

        <button
          type="button"
          onClick={toggleHudMiniMode}
          title={hudMiniMode ? "Expand HUD" : "Mini HUD"}
          className="rounded-full p-1 text-zinc-400 hover:bg-zinc-800 hover:text-zinc-100"
        >
          {hudMiniMode ? <Maximize2 className="h-3 w-3" /> : <Minimize2 className="h-3 w-3" />}
        </button>

        {!hudMiniMode && (
          <button
            type="button"
            title="Cancel recording"
            className="rounded-full p-1 text-zinc-400 hover:bg-zinc-800 hover:text-rose-400"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        )}
      </div>
    </div>
  );
}
