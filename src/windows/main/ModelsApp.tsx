import { useCallback, useEffect, useState } from "react";
import {
  CheckCircle2,
  Cpu,
  Download,
  FolderOpen,
  HardDrive,
  LoaderCircle,
  PowerOff,
  Trash2,
  X,
} from "lucide-react";
import {
  cancelModelDownload,
  deleteLocalModel,
  downloadLocalModel,
  listenModelDownload,
  listLocalModels,
  unloadLoadedModels,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type { LocalModelEngine, LocalModelInfo, ModelDownloadProgress } from "@/types/ipc";

type EngineFilter = "all" | LocalModelEngine;

function formatBytesMb(bytes: number): string {
  return `${(bytes / 1_000_000).toFixed(1)} MB`;
}

export function ModelsApp() {
  const { settings, modes, updateSettings, saveMode } = useAppStore();

  const [models, setModels] = useState<LocalModelInfo[]>([]);
  const [loading, setLoading] = useState(true);
  const [filter, setFilter] = useState<EngineFilter>("all");
  const [downloads, setDownloads] = useState<Record<string, ModelDownloadProgress>>({});
  const [idleMinutesInput, setIdleMinutesInput] = useState<string>(() =>
    String(settings?.modelIdleUnloadMinutes ?? 10),
  );
  const [modelsDirInput, setModelsDirInput] = useState<string>(() => settings?.modelsDir ?? "");
  const [savingSettings, setSavingSettings] = useState(false);
  const [unloading, setUnloading] = useState(false);
  const [busyModelId, setBusyModelId] = useState<string | null>(null);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  const refreshModels = useCallback(async () => {
    try {
      const next = await listLocalModels();
      setModels(next);
      setErrorMessage(null);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    setIdleMinutesInput(String(settings?.modelIdleUnloadMinutes ?? 10));
    setModelsDirInput(settings?.modelsDir ?? "");
  }, [settings?.modelIdleUnloadMinutes, settings?.modelsDir]);

  useEffect(() => {
    void refreshModels();
    let unlisten: (() => void) | undefined;
    void listenModelDownload((progress) => {
      setDownloads((current) => ({ ...current, [progress.modelId]: progress }));
      if (progress.status === "completed") {
        setStatusMessage(`Downloaded and verified '${progress.modelId}'.`);
        setErrorMessage(null);
        void refreshModels();
      } else if (progress.status === "cancelled") {
        setStatusMessage(`Paused download for '${progress.modelId}' (partial file kept for resume).`);
      } else if (progress.status === "failed") {
        setErrorMessage(progress.error ?? `Download failed for '${progress.modelId}'.`);
      }
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
    };
  }, [refreshModels]);

  const activeMode = modes.find((mode) => mode.id === settings?.activeModeId);
  const loadedModel = models.find((model) => model.loaded) ?? null;
  const filteredModels =
    filter === "all" ? models : models.filter((model) => model.engine === filter);

  async function handleDownload(modelId: string) {
    setErrorMessage(null);
    setStatusMessage(null);
    setBusyModelId(modelId);
    try {
      await downloadLocalModel(modelId);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusyModelId(null);
    }
  }

  async function handleCancel(modelId: string) {
    setErrorMessage(null);
    try {
      await cancelModelDownload(modelId);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleDelete(modelId: string) {
    setErrorMessage(null);
    setStatusMessage(null);
    setBusyModelId(modelId);
    try {
      await deleteLocalModel(modelId);
      setDownloads((current) => {
        const next = { ...current };
        delete next[modelId];
        return next;
      });
      await refreshModels();
      setStatusMessage(`Deleted local weights for '${modelId}'.`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusyModelId(null);
    }
  }

  async function handleSelectForActiveMode(model: LocalModelInfo) {
    if (!activeMode) {
      setErrorMessage("No active Mode is loaded.");
      return;
    }
    setErrorMessage(null);
    setStatusMessage(null);
    setBusyModelId(model.id);
    try {
      await saveMode({
        ...activeMode,
        voiceModel: {
          ...activeMode.voiceModel,
          providerId: model.engine === "whisper" ? "local-whisper" : "local-parakeet",
          providerKind: model.engine === "whisper" ? "localWhisper" : "localParakeet",
          modelId: model.id,
        },
      });
      setStatusMessage(`Set '${model.displayName}' as Voice Model for ${activeMode.name}.`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setBusyModelId(null);
    }
  }

  async function handleUnloadNow() {
    setUnloading(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const unloaded = await unloadLoadedModels();
      await refreshModels();
      setStatusMessage(
        unloaded ? "Unloaded active local model from memory." : "No local model was loaded.",
      );
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setUnloading(false);
    }
  }

  async function handleSaveModelSettings(event: React.FormEvent) {
    event.preventDefault();
    if (!settings) return;
    const parsedMinutes = Number(idleMinutesInput);
    if (!Number.isInteger(parsedMinutes) || parsedMinutes < 0 || parsedMinutes > 1440) {
      setErrorMessage("Idle unload minutes must be a whole number between 0 and 1440.");
      return;
    }
    setSavingSettings(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const trimmedDir = modelsDirInput.trim();
      await updateSettings({
        ...settings,
        modelIdleUnloadMinutes: parsedMinutes,
        modelsDir: trimmedDir ? trimmedDir : null,
      });
      await refreshModels();
      setStatusMessage("Saved local model storage & idle-unload settings.");
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setSavingSettings(false);
    }
  }

  return (
    <div className="space-y-6 max-w-5xl" data-testid="models-view">
      <section className="grid gap-4 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)]">
        <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4 space-y-3">
          <div className="flex items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Cpu className="h-4 w-4 text-indigo-400" />
              <h2 className="text-sm font-medium text-zinc-200">Memory &amp; Loaded Engine</h2>
            </div>
            <span
              data-testid="loaded-model-status"
              className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                loadedModel
                  ? "bg-emerald-500/10 text-emerald-400"
                  : "bg-zinc-800 text-zinc-400"
              }`}
            >
              {loadedModel ? `Loaded: ${loadedModel.displayName}` : "Unloaded"}
            </span>
          </div>
          <p className="text-xs text-zinc-400">
            Active models stay warm across consecutive dictations and unload automatically after{" "}
            {settings?.modelIdleUnloadMinutes ?? 10} minute(s) of inactivity (0 disables auto-unload).
          </p>
          <button
            type="button"
            onClick={() => void handleUnloadNow()}
            disabled={unloading}
            data-testid="unload-models-btn"
            className="inline-flex items-center gap-1.5 rounded-lg bg-zinc-800 px-3 py-2 text-xs font-medium text-zinc-100 hover:bg-zinc-700 disabled:opacity-50"
          >
            {unloading ? (
              <LoaderCircle className="h-3.5 w-3.5 animate-spin" />
            ) : (
              <PowerOff className="h-3.5 w-3.5" />
            )}
            <span>Unload Now</span>
          </button>
        </div>

        <form
          onSubmit={handleSaveModelSettings}
          className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4 space-y-3"
          data-testid="model-settings-form"
        >
          <div className="flex items-center gap-2">
            <FolderOpen className="h-4 w-4 text-zinc-400" />
            <h2 className="text-sm font-medium text-zinc-200">Model Storage &amp; Idle Timer</h2>
          </div>
          <div className="grid gap-3 sm:grid-cols-[minmax(0,1fr)_160px]">
            <label className="block space-y-1 text-xs">
              <span className="text-zinc-400">Custom Models Folder (blank = default)</span>
              <input
                type="text"
                value={modelsDirInput}
                onChange={(event) => setModelsDirInput(event.target.value)}
                placeholder="<dataDir>/models"
                data-testid="models-dir-input"
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
              />
            </label>
            <label className="block space-y-1 text-xs">
              <span className="text-zinc-400">Idle Unload (min)</span>
              <input
                type="number"
                min={0}
                max={1440}
                value={idleMinutesInput}
                onChange={(event) => setIdleMinutesInput(event.target.value)}
                data-testid="idle-unload-input"
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
              />
            </label>
          </div>
          <button
            type="submit"
            disabled={savingSettings || !settings}
            data-testid="save-model-settings-btn"
            className="rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-400 disabled:opacity-50"
          >
            {savingSettings ? "Saving..." : "Save Model Settings"}
          </button>
        </form>
      </section>

      <section className="space-y-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5">
            {(
              [
                { id: "all", label: "All Models" },
                { id: "whisper", label: "Whisper (whisper.cpp)" },
                { id: "parakeet", label: "Parakeet (ONNX)" },
              ] as const
            ).map((tab) => (
              <button
                key={tab.id}
                type="button"
                onClick={() => setFilter(tab.id)}
                data-testid={`filter-${tab.id}`}
                className={`rounded-lg px-3 py-1.5 text-xs font-medium transition-colors ${
                  filter === tab.id
                    ? "bg-zinc-800 text-zinc-100"
                    : "text-zinc-400 hover:bg-zinc-900 hover:text-zinc-200"
                }`}
              >
                {tab.label}
              </button>
            ))}
          </div>
          {activeMode && (
            <div className="text-xs text-zinc-400">
              Active Mode ({activeMode.name}):{" "}
              <span className="font-medium text-zinc-200">{activeMode.voiceModel.modelId}</span>
            </div>
          )}
        </div>

        {loading ? (
          <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-6 text-xs text-zinc-400">
            Loading local model catalog...
          </div>
        ) : (
          <div className="grid gap-3 md:grid-cols-2" data-testid="models-catalog-grid">
            {filteredModels.map((model) => {
              const progress = downloads[model.id];
              const isDownloading =
                progress?.status === "downloading" || progress?.status === "verifying";
              const isPaused = progress?.status === "cancelled";
              const pct =
                progress?.totalBytes && progress.totalBytes > 0
                  ? Math.min(100, Math.round((progress.downloadedBytes / progress.totalBytes) * 100))
                  : 0;
              const isActiveVoiceModel =
                activeMode?.voiceModel.modelId === model.id &&
                ((model.engine === "whisper" &&
                  activeMode.voiceModel.providerKind === "localWhisper") ||
                  (model.engine === "parakeet" &&
                    activeMode.voiceModel.providerKind === "localParakeet"));

              return (
                <div
                  key={model.id}
                  data-testid={`model-card-${model.id}`}
                  className={`rounded-xl border p-4 space-y-3 ${
                    isActiveVoiceModel
                      ? "border-indigo-500/60 bg-indigo-500/10"
                      : "border-zinc-800/80 bg-zinc-900/40"
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex flex-wrap items-center gap-2">
                        <h3 className="text-sm font-medium text-zinc-100">{model.displayName}</h3>
                        {model.loaded && (
                          <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-medium text-emerald-400">
                            Loaded
                          </span>
                        )}
                        {isActiveVoiceModel && (
                          <span className="rounded-full bg-indigo-500/20 px-2 py-0.5 text-[10px] font-medium text-indigo-300">
                            Active Mode
                          </span>
                        )}
                      </div>
                      <div className="mt-0.5 text-[11px] text-zinc-500">
                        <code>{model.id}</code> · {model.quantization}
                      </div>
                    </div>
                    <span
                      className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium ${
                        model.downloaded
                          ? "bg-emerald-500/10 text-emerald-400"
                          : "bg-zinc-800 text-zinc-400"
                      }`}
                    >
                      {model.downloaded ? "Downloaded" : "Available"}
                    </span>
                  </div>

                  <div className="flex flex-wrap items-center gap-2 text-[11px] text-zinc-400">
                    <span className="inline-flex items-center gap-1 rounded bg-zinc-950/80 px-2 py-0.5">
                      <HardDrive className="h-3 w-3 text-zinc-500" />
                      {model.diskSizeMb} MB disk
                    </span>
                    <span className="inline-flex items-center gap-1 rounded bg-zinc-950/80 px-2 py-0.5">
                      <Cpu className="h-3 w-3 text-zinc-500" />
                      ~{model.estimatedRamMb} MB RAM/VRAM
                    </span>
                    <span className="rounded bg-zinc-950/80 px-2 py-0.5">{model.languages}</span>
                    {model.accelerator && (
                      <span className="rounded bg-zinc-800/80 px-2 py-0.5 text-zinc-300">
                        {model.accelerator}
                      </span>
                    )}
                  </div>

                  {isDownloading && progress && (
                    <div className="space-y-1" data-testid={`download-progress-${model.id}`}>
                      <div className="flex items-center justify-between text-[11px] text-zinc-300">
                        <span>
                          {progress.status === "verifying" ? "Verifying SHA-256..." : "Downloading..."}
                        </span>
                        <span className="tabular-nums">
                          {formatBytesMb(progress.downloadedBytes)}
                          {progress.totalBytes ? ` / ${formatBytesMb(progress.totalBytes)} (${pct}%)` : ""}
                        </span>
                      </div>
                      <div className="h-1.5 w-full overflow-hidden rounded-full bg-zinc-800">
                        <div
                          className="h-full bg-indigo-500 transition-all duration-100"
                          style={{ width: `${pct}%` }}
                        />
                      </div>
                    </div>
                  )}

                  <div className="flex flex-wrap items-center gap-2 pt-1">
                    {isDownloading ? (
                      <button
                        type="button"
                        onClick={() => void handleCancel(model.id)}
                        data-testid={`cancel-download-${model.id}`}
                        className="inline-flex items-center gap-1 rounded-lg bg-zinc-800 px-3 py-1.5 text-xs font-medium text-amber-300 hover:bg-zinc-700"
                      >
                        <X className="h-3.5 w-3.5" />
                        <span>Cancel</span>
                      </button>
                    ) : !model.downloaded ? (
                      <button
                        type="button"
                        onClick={() => void handleDownload(model.id)}
                        disabled={busyModelId === model.id}
                        data-testid={`download-model-${model.id}`}
                        className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-400 disabled:opacity-50"
                      >
                        <Download className="h-3.5 w-3.5" />
                        <span>{isPaused ? "Resume" : "Download"}</span>
                      </button>
                    ) : (
                      <>
                        <button
                          type="button"
                          onClick={() => void handleSelectForActiveMode(model)}
                          disabled={busyModelId === model.id || isActiveVoiceModel}
                          data-testid={`use-model-${model.id}`}
                          className="inline-flex items-center gap-1.5 rounded-lg bg-zinc-800 px-3 py-1.5 text-xs font-medium text-zinc-100 hover:bg-zinc-700 disabled:opacity-50"
                        >
                          <CheckCircle2 className="h-3.5 w-3.5 text-emerald-400" />
                          <span>
                            {isActiveVoiceModel
                              ? `Active in ${activeMode?.name ?? "Mode"}`
                              : `Use in ${activeMode?.name ?? "Active Mode"}`}
                          </span>
                        </button>
                        <button
                          type="button"
                          onClick={() => void handleDelete(model.id)}
                          disabled={busyModelId === model.id}
                          data-testid={`delete-model-${model.id}`}
                          className="inline-flex items-center gap-1 rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-xs font-medium text-rose-300 hover:bg-rose-500/10 disabled:opacity-50"
                        >
                          <Trash2 className="h-3.5 w-3.5" />
                          <span>Delete</span>
                        </button>
                      </>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      {statusMessage && (
        <p className="text-xs text-emerald-400" role="status" data-testid="models-status">
          {statusMessage}
        </p>
      )}
      {errorMessage && (
        <p className="text-xs text-rose-400" role="alert" data-testid="models-error">
          {errorMessage}
        </p>
      )}
    </div>
  );
}
