import { useCallback, useEffect, useMemo, useState } from "react";
import {
  Activity,
  Check,
  Copy,
  Database,
  Play,
  RefreshCw,
  RotateCcw,
  Search,
  Shield,
  Trash2,
  Volume2,
  VolumeX,
} from "lucide-react";
import {
  clearHistory,
  deleteDictation,
  getUsageSummary,
  listLocalModels,
  purgeAudioFilesOnly,
  queryHistory,
  readAudioBase64,
  reprocessDictation,
  runRetentionPurge,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type {
  DictationRecord,
  DictationStatus,
  LocalModelInfo,
  SttProviderKind,
  UsageSummary,
  VoiceModelRef,
} from "@/types/ipc";

const PAGE_SIZE = 20;

interface DiffToken {
  text: string;
  kind: "same" | "removed" | "added";
}

function buildWordDiff(rawText: string, finalText: string): {
  rawTokens: DiffToken[];
  finalTokens: DiffToken[];
} {
  const left = rawText.trim() ? rawText.trim().split(/\s+/) : [];
  const right = finalText.trim() ? finalText.trim().split(/\s+/) : [];
  if (left.length * right.length > 20_000) {
    return {
      rawTokens: left.map((text) => ({ text, kind: "same" })),
      finalTokens: right.map((text) => ({ text, kind: "same" })),
    };
  }

  const dp: number[][] = Array.from({ length: left.length + 1 }, () =>
    Array<number>(right.length + 1).fill(0),
  );
  for (let i = left.length - 1; i >= 0; i -= 1) {
    for (let j = right.length - 1; j >= 0; j -= 1) {
      dp[i][j] =
        left[i] === right[j]
          ? dp[i + 1][j + 1] + 1
          : Math.max(dp[i + 1][j], dp[i][j + 1]);
    }
  }

  const rawTokens: DiffToken[] = [];
  const finalTokens: DiffToken[] = [];
  let i = 0;
  let j = 0;
  while (i < left.length && j < right.length) {
    if (left[i] === right[j]) {
      rawTokens.push({ text: left[i], kind: "same" });
      finalTokens.push({ text: right[j], kind: "same" });
      i += 1;
      j += 1;
    } else if (dp[i + 1][j] >= dp[i][j + 1]) {
      rawTokens.push({ text: left[i], kind: "removed" });
      i += 1;
    } else {
      finalTokens.push({ text: right[j], kind: "added" });
      j += 1;
    }
  }
  while (i < left.length) {
    rawTokens.push({ text: left[i], kind: "removed" });
    i += 1;
  }
  while (j < right.length) {
    finalTokens.push({ text: right[j], kind: "added" });
    j += 1;
  }
  return { rawTokens, finalTokens };
}

function formatDateTime(iso: string): string {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) {
    return iso;
  }
  return date.toLocaleString();
}

function formatCost(cost?: number): string {
  if (cost === undefined || cost === null) {
    return "—";
  }
  return `$${cost.toFixed(4)}`;
}

function toSttKind(kind: string): SttProviderKind {
  switch (kind) {
    case "localWhisper":
      return "localWhisper";
    case "localParakeet":
      return "localParakeet";
    case "openai":
      return "openai";
    case "gemini":
      return "gemini";
    default:
      return "openaiCompat";
  }
}

export function HistoryApp() {
  const { modes, providers, settings, updateSettings } = useAppStore();

  const [records, setRecords] = useState<DictationRecord[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [summary, setSummary] = useState<UsageSummary | null>(null);
  const [localModels, setLocalModels] = useState<LocalModelInfo[]>([]);

  const [searchText, setSearchText] = useState("");
  const [debouncedQuery, setDebouncedQuery] = useState("");
  const [modeFilter, setModeFilter] = useState("");
  const [statusFilter, setStatusFilter] = useState<DictationStatus | "">("");
  const [offset, setOffset] = useState(0);
  const [loading, setLoading] = useState(false);

  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [copiedField, setCopiedField] = useState<"raw" | "final" | null>(null);

  const [audioDataUri, setAudioDataUri] = useState<string | null>(null);
  const [audioLoading, setAudioLoading] = useState(false);

  const [reprocessOpen, setReprocessOpen] = useState(false);
  const [reprocessModeId, setReprocessModeId] = useState("");
  const [reprocessVoiceChoice, setReprocessVoiceChoice] = useState("keep-raw");
  const [reprocessBusy, setReprocessBusy] = useState(false);

  const [retentionPanelOpen, setRetentionPanelOpen] = useState(false);
  const [saveAudioDraft, setSaveAudioDraft] = useState(settings?.retention.saveAudioFiles ?? true);
  const [retentionDaysDraft, setRetentionDaysDraft] = useState(
    settings?.retention.retentionDays != null ? String(settings.retention.retentionDays) : "",
  );
  const [maxEntriesDraft, setMaxEntriesDraft] = useState(
    settings?.retention.maxEntries != null ? String(settings.retention.maxEntries) : "",
  );
  const [confirmAction, setConfirmAction] = useState<"purge-audio" | "clear-all" | null>(null);

  useEffect(() => {
    const timer = window.setTimeout(() => {
      setDebouncedQuery(searchText.trim());
      setOffset(0);
    }, 150);
    return () => window.clearTimeout(timer);
  }, [searchText]);

  useEffect(() => {
    if (!settings) {
      return;
    }
    setSaveAudioDraft(settings.retention.saveAudioFiles);
    setRetentionDaysDraft(
      settings.retention.retentionDays != null ? String(settings.retention.retentionDays) : "",
    );
    setMaxEntriesDraft(
      settings.retention.maxEntries != null ? String(settings.retention.maxEntries) : "",
    );
  }, [settings]);

  const refreshData = useCallback(async () => {
    setLoading(true);
    try {
      const [rows, usage] = await Promise.all([
        queryHistory({
          query: debouncedQuery || undefined,
          modeId: modeFilter || undefined,
          status: statusFilter || undefined,
          limit: PAGE_SIZE,
          offset,
        }),
        getUsageSummary(),
      ]);
      setRecords(rows);
      setSummary(usage);
      setSelectedId((prev) => {
        if (prev && rows.some((row) => row.id === prev)) {
          return prev;
        }
        return rows[0]?.id ?? null;
      });
      setErrorMessage(null);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setLoading(false);
    }
  }, [debouncedQuery, modeFilter, statusFilter, offset]);

  useEffect(() => {
    void refreshData();
  }, [refreshData]);

  useEffect(() => {
    void listLocalModels()
      .then(setLocalModels)
      .catch(() => {
        // Non-fatal in history drawer when listing optional overrides.
      });
  }, []);

  const selectedRecord = useMemo(
    () => records.find((item) => item.id === selectedId) ?? null,
    [records, selectedId],
  );

  useEffect(() => {
    setAudioDataUri(null);
    setCopiedField(null);
    setReprocessOpen(false);
  }, [selectedRecord?.id]);

  const voiceChoices = useMemo(() => {
    const options: { key: string; label: string; ref: VoiceModelRef }[] = [];
    for (const model of localModels) {
      const providerId = model.engine === "parakeet" ? "local-parakeet" : "local-whisper";
      const providerKind: SttProviderKind =
        model.engine === "parakeet" ? "localParakeet" : "localWhisper";
      options.push({
        key: `${providerId}:${model.id}`,
        label: `${model.displayName} (${model.downloaded ? "Local ready" : "Local catalog"})`,
        ref: {
          providerId,
          providerKind,
          modelId: model.id,
          language: "auto",
          translateToEnglish: false,
        },
      });
    }
    for (const provider of providers) {
      if (!provider.capabilities.includes("stt")) {
        continue;
      }
      const modelId = provider.defaultModel || "whisper-1";
      options.push({
        key: `${provider.id}:${modelId}`,
        label: `${provider.displayName} · ${modelId}`,
        ref: {
          providerId: provider.id,
          providerKind: toSttKind(provider.kind),
          modelId,
          language: "auto",
          translateToEnglish: false,
        },
      });
    }
    return options;
  }, [localModels, providers]);

  const diffTokens = useMemo(() => {
    if (!selectedRecord) {
      return { rawTokens: [], finalTokens: [] };
    }
    return buildWordDiff(
      selectedRecord.rawTranscript ?? "",
      selectedRecord.finalText ?? "",
    );
  }, [selectedRecord]);

  async function handleLoadAudio(record: DictationRecord) {
    setAudioLoading(true);
    setErrorMessage(null);
    try {
      const base64 = await readAudioBase64(record.id);
      if (!base64) {
        setAudioDataUri(null);
        setStatusMessage("No saved WAV audio was found for this dictation.");
      } else {
        setAudioDataUri(`data:audio/wav;base64,${base64}`);
      }
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setAudioLoading(false);
    }
  }

  async function handleCopyText(kind: "raw" | "final", text?: string) {
    if (!text) {
      return;
    }
    try {
      await navigator.clipboard.writeText(text);
      setCopiedField(kind);
      setStatusMessage(
        kind === "raw" ? "Copied raw transcript to clipboard." : "Copied final text to clipboard.",
      );
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  function openReprocessDrawer(record: DictationRecord) {
    const modeExists = modes.some((mode) => mode.id === record.modeId);
    setReprocessModeId(modeExists ? record.modeId : (modes[0]?.id ?? ""));
    const hasRaw = Boolean(record.rawTranscript && record.rawTranscript.trim().length > 0);
    setReprocessVoiceChoice(
      hasRaw ? "keep-raw" : (voiceChoices[0]?.key ?? "keep-raw"),
    );
    setReprocessOpen(true);
  }

  async function handleRunReprocess() {
    if (!selectedRecord) {
      return;
    }
    setReprocessBusy(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const voiceOption = voiceChoices.find((item) => item.key === reprocessVoiceChoice);
      const updated = await reprocessDictation(
        selectedRecord.id,
        voiceOption ? voiceOption.ref : null,
        reprocessModeId || null,
      );
      setRecords((prev) =>
        prev.map((item) => (item.id === updated.id ? updated : item)),
      );
      const usage = await getUsageSummary();
      setSummary(usage);
      setReprocessOpen(false);
      setStatusMessage(`Reprocessed dictation '${updated.modeName}' cleanly.`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setReprocessBusy(false);
    }
  }

  async function handleDeleteRecord(recordId: string) {
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      await deleteDictation(recordId);
      setStatusMessage("Deleted dictation record.");
      await refreshData();
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleSaveRetention() {
    if (!settings) {
      return;
    }
    const parsedDays = retentionDaysDraft.trim() ? Number(retentionDaysDraft) : null;
    const parsedMax = maxEntriesDraft.trim() ? Number(maxEntriesDraft) : null;
    if (
      (parsedDays !== null && (!Number.isInteger(parsedDays) || parsedDays < 0)) ||
      (parsedMax !== null && (!Number.isInteger(parsedMax) || parsedMax < 1))
    ) {
      setErrorMessage("Retention days (>= 0) and max entries (>= 1) must be valid whole numbers.");
      return;
    }
    try {
      await updateSettings({
        ...settings,
        retention: {
          saveAudioFiles: saveAudioDraft,
          retentionDays: parsedDays,
          maxEntries: parsedMax,
        },
      });
      setErrorMessage(null);
      setStatusMessage("Saved retention & privacy policy.");
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleRunRetentionPurge() {
    try {
      const deleted = await runRetentionPurge();
      setStatusMessage(`Retention purge removed ${deleted} expired/excess record(s).`);
      setErrorMessage(null);
      await refreshData();
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handlePurgeAudioOnly() {
    try {
      const removed = await purgeAudioFilesOnly();
      setConfirmAction(null);
      setAudioDataUri(null);
      setStatusMessage(`Removed ${removed} saved WAV audio file(s); transcripts kept.`);
      setErrorMessage(null);
      await refreshData();
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleClearHistory() {
    try {
      const removed = await clearHistory();
      setConfirmAction(null);
      setAudioDataUri(null);
      setStatusMessage(`Cleared ${removed} dictation history record(s).`);
      setErrorMessage(null);
      await refreshData();
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  return (
    <div className="space-y-6" data-testid="history-view">
      {errorMessage && (
        <div
          className="rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-xs text-rose-200"
          data-testid="history-error"
        >
          {errorMessage}
        </div>
      )}
      {statusMessage && (
        <div
          className="rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-xs text-emerald-200"
          data-testid="history-status"
        >
          {statusMessage}
        </div>
      )}

      {/* BYOK Usage / Telemetry Summary */}
      <section className="grid gap-3 sm:grid-cols-2 lg:grid-cols-4" data-testid="usage-summary-cards">
        <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4">
          <div className="flex items-center justify-between text-xs text-zinc-400">
            <span>Total Dictations</span>
            <Database className="h-3.5 w-3.5 text-indigo-400" />
          </div>
          <div className="mt-1.5 text-2xl font-semibold text-zinc-100" data-testid="usage-total-dictations">
            {summary?.totalDictations ?? 0}
          </div>
          <div className="mt-1 text-[11px] text-zinc-400">
            {summary?.completedDictations ?? 0} completed · {summary?.failedDictations ?? 0} failed
          </div>
        </div>

        <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4">
          <div className="flex items-center justify-between text-xs text-zinc-400">
            <span>Avg Latency (STT / LLM)</span>
            <Activity className="h-3.5 w-3.5 text-emerald-400" />
          </div>
          <div className="mt-1.5 text-2xl font-semibold text-zinc-100" data-testid="usage-avg-latency">
            {Math.round(summary?.averageSttLatencyMs ?? 0)} / {Math.round(summary?.averageLlmLatencyMs ?? 0)} ms
          </div>
          <div className="mt-1 text-[11px] text-zinc-400">Local + cloud end-to-end average</div>
        </div>

        <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4">
          <div className="text-xs text-zinc-400">Total LLM Tokens</div>
          <div className="mt-1.5 text-2xl font-semibold text-zinc-100" data-testid="usage-total-tokens">
            {((summary?.totalInputTokens ?? 0) + (summary?.totalOutputTokens ?? 0)).toLocaleString()}
          </div>
          <div className="mt-1 text-[11px] text-zinc-400">
            {summary?.totalInputTokens ?? 0} in · {summary?.totalOutputTokens ?? 0} out
          </div>
        </div>

        <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4">
          <div className="text-xs text-zinc-400">Estimated API Spend</div>
          <div className="mt-1.5 text-2xl font-semibold text-zinc-100" data-testid="usage-estimated-cost">
            ${(summary?.estimatedCostUsd ?? 0).toFixed(4)}
          </div>
          <div className="mt-1 text-[11px] text-zinc-400">Local Whisper/Parakeet &amp; Ollama = $0.00</div>
        </div>
      </section>

      {/* Retention & Privacy Controls */}
      <section className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Shield className="h-4 w-4 text-indigo-400" />
            <div>
              <div className="text-sm font-medium text-zinc-200">Retention &amp; Privacy Controls</div>
              <div className="text-xs text-zinc-400">
                Audio capture retention, automatic age/count pruning, and manual WAV/DB purges.
              </div>
            </div>
          </div>
          <button
            type="button"
            onClick={() => setRetentionPanelOpen((open) => !open)}
            className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-zinc-500"
            data-testid="toggle-retention-panel-btn"
          >
            {retentionPanelOpen ? "Hide Policy" : "Manage Retention"}
          </button>
        </div>

        {retentionPanelOpen && (
          <div className="mt-4 space-y-4 border-t border-zinc-800/80 pt-4" data-testid="retention-panel">
            <div className="grid gap-4 sm:grid-cols-3">
              <label className="flex items-center gap-2 rounded-lg border border-zinc-800 bg-zinc-950/70 px-3 py-2 text-xs text-zinc-200">
                <input
                  type="checkbox"
                  checked={saveAudioDraft}
                  onChange={(e) => setSaveAudioDraft(e.target.checked)}
                  className="accent-indigo-500"
                  data-testid="retention-save-audio-checkbox"
                />
                <span>Save audio WAV files</span>
              </label>
              <label className="block text-xs">
                <span className="mb-1 block text-zinc-400">Auto-delete after (days)</span>
                <input
                  type="number"
                  min={0}
                  value={retentionDaysDraft}
                  onChange={(e) => setRetentionDaysDraft(e.target.value)}
                  placeholder="Unlimited"
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-100 outline-none focus:border-indigo-500"
                  data-testid="retention-days-input"
                />
              </label>
              <label className="block text-xs">
                <span className="mb-1 block text-zinc-400">Max history entries</span>
                <input
                  type="number"
                  min={1}
                  value={maxEntriesDraft}
                  onChange={(e) => setMaxEntriesDraft(e.target.value)}
                  placeholder="Unlimited"
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-100 outline-none focus:border-indigo-500"
                  data-testid="retention-max-entries-input"
                />
              </label>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <button
                type="button"
                onClick={handleSaveRetention}
                className="rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-400"
                data-testid="save-retention-btn"
              >
                Save Policy
              </button>
              <button
                type="button"
                onClick={handleRunRetentionPurge}
                className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs font-medium text-zinc-200 hover:border-zinc-500"
                data-testid="run-retention-purge-btn"
              >
                Run Retention Purge
              </button>

              {confirmAction === "purge-audio" ? (
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={handlePurgeAudioOnly}
                    className="rounded-lg bg-amber-500 px-3 py-1.5 text-xs font-medium text-zinc-950 hover:bg-amber-400"
                    data-testid="confirm-purge-audio-btn"
                  >
                    Confirm Delete Audio
                  </button>
                  <button
                    type="button"
                    onClick={() => setConfirmAction(null)}
                    className="rounded-lg border border-zinc-700 px-2.5 py-1.5 text-xs text-zinc-300"
                  >
                    Cancel
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  onClick={() => setConfirmAction("purge-audio")}
                  className="rounded-lg border border-amber-500/40 bg-amber-500/10 px-3 py-1.5 text-xs font-medium text-amber-200 hover:bg-amber-500/20"
                  data-testid="purge-audio-btn"
                >
                  Delete Audio Files Only
                </button>
              )}

              {confirmAction === "clear-all" ? (
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    onClick={handleClearHistory}
                    className="rounded-lg bg-rose-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-rose-400"
                    data-testid="confirm-clear-history-btn"
                  >
                    Confirm Clear All
                  </button>
                  <button
                    type="button"
                    onClick={() => setConfirmAction(null)}
                    className="rounded-lg border border-zinc-700 px-2.5 py-1.5 text-xs text-zinc-300"
                  >
                    Cancel
                  </button>
                </div>
              ) : (
                <button
                  type="button"
                  onClick={() => setConfirmAction("clear-all")}
                  className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-xs font-medium text-rose-200 hover:bg-rose-500/20"
                  data-testid="clear-history-btn"
                >
                  Clear All History
                </button>
              )}
            </div>
          </div>
        )}
      </section>

      {/* Search & Filters */}
      <section className="flex flex-wrap items-center gap-3">
        <div className="relative min-w-[220px] flex-1">
          <Search className="pointer-events-none absolute top-2.5 left-3 h-4 w-4 text-zinc-500" />
          <input
            type="search"
            value={searchText}
            onChange={(e) => setSearchText(e.target.value)}
            placeholder="Search transcripts, modes, or active apps (FTS5)..."
            className="w-full rounded-lg border border-zinc-800 bg-zinc-900 py-2 pr-3 pl-9 text-xs text-zinc-100 outline-none focus:border-indigo-500"
            data-testid="history-search-input"
          />
        </div>

        <select
          value={modeFilter}
          onChange={(e) => {
            setModeFilter(e.target.value);
            setOffset(0);
          }}
          className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-zinc-200 outline-none focus:border-indigo-500"
          data-testid="history-mode-filter"
        >
          <option value="">All Modes</option>
          {modes.map((mode) => (
            <option key={mode.id} value={mode.id}>
              {mode.name}
            </option>
          ))}
        </select>

        <select
          value={statusFilter}
          onChange={(e) => {
            setStatusFilter(e.target.value as DictationStatus | "");
            setOffset(0);
          }}
          className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-zinc-200 outline-none focus:border-indigo-500"
          data-testid="history-status-filter"
        >
          <option value="">All Statuses</option>
          <option value="completed">Completed</option>
          <option value="failed">Failed</option>
          <option value="pending">Pending</option>
        </select>

        <button
          type="button"
          onClick={() => void refreshData()}
          className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-zinc-200 hover:border-zinc-600"
          data-testid="history-refresh-btn"
        >
          <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          Refresh
        </button>
      </section>

      {/* Main Split Explorer */}
      <div className="grid gap-6 lg:grid-cols-[360px_1fr]">
        {/* History List */}
        <div className="space-y-3">
          <div className="space-y-2" data-testid="history-list">
            {records.length === 0 ? (
              <div className="rounded-xl border border-dashed border-zinc-800 bg-zinc-900/20 p-6 text-center text-xs text-zinc-500">
                No matching dictation records.
              </div>
            ) : (
              records.map((record) => {
                const selected = record.id === selectedRecord?.id;
                const preview =
                  record.finalText ||
                  record.rawTranscript ||
                  record.errorMessage ||
                  "(empty dictation)";
                return (
                  <button
                    key={record.id}
                    type="button"
                    onClick={() => setSelectedId(record.id)}
                    className={`w-full rounded-xl border p-3.5 text-left transition-colors ${
                      selected
                        ? "border-indigo-500/70 bg-indigo-500/10"
                        : "border-zinc-800/80 bg-zinc-900/40 hover:border-zinc-700"
                    }`}
                    data-testid={`history-item-${record.id}`}
                  >
                    <div className="flex items-center justify-between gap-2">
                      <div className="flex items-center gap-1.5">
                        <span
                          className={`rounded-full px-2 py-0.5 text-[10px] font-medium ${
                            record.status === "completed"
                              ? "bg-emerald-500/15 text-emerald-300"
                              : record.status === "failed"
                                ? "bg-rose-500/15 text-rose-300"
                                : "bg-amber-500/15 text-amber-300"
                          }`}
                        >
                          {record.status}
                        </span>
                        <span className="text-xs font-medium text-zinc-200">
                          {record.modeName}
                        </span>
                      </div>
                      <span className="text-[11px] text-zinc-500">
                        {record.audioPath ? (
                          <Volume2 className="inline h-3 w-3 text-indigo-400" />
                        ) : (
                          <VolumeX className="inline h-3 w-3 text-zinc-600" />
                        )}
                      </span>
                    </div>
                    <p className="mt-1.5 line-clamp-2 text-xs text-zinc-300">{preview}</p>
                    <div className="mt-2 flex items-center justify-between text-[11px] text-zinc-500">
                      <span>{record.activeAppName ?? "Desktop"}</span>
                      <span>
                        {(record.metrics.audioDurationMs / 1000).toFixed(1)}s ·{" "}
                        {record.metrics.totalLatencyMs}ms
                      </span>
                    </div>
                  </button>
                );
              })
            )}
          </div>

          <div className="flex items-center justify-between text-xs text-zinc-400">
            <button
              type="button"
              disabled={offset === 0}
              onClick={() => setOffset((prev) => Math.max(0, prev - PAGE_SIZE))}
              className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-1.5 disabled:opacity-40"
              data-testid="history-prev-page-btn"
            >
              Previous
            </button>
            <span>Offset {offset}</span>
            <button
              type="button"
              disabled={records.length < PAGE_SIZE}
              onClick={() => setOffset((prev) => prev + PAGE_SIZE)}
              className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-1.5 disabled:opacity-40"
              data-testid="history-next-page-btn"
            >
              Next
            </button>
          </div>
        </div>

        {/* Detail Inspector */}
        {selectedRecord ? (
          <div
            className="space-y-5 rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5"
            data-testid="history-detail"
          >
            <div className="flex flex-wrap items-start justify-between gap-3 border-b border-zinc-800/80 pb-4">
              <div>
                <div className="flex items-center gap-2">
                  <h2 className="text-base font-semibold text-zinc-100">
                    {selectedRecord.modeName}
                  </h2>
                  <span
                    className={`rounded-full px-2 py-0.5 text-[11px] font-medium ${
                      selectedRecord.status === "completed"
                        ? "bg-emerald-500/15 text-emerald-300"
                        : selectedRecord.status === "failed"
                          ? "bg-rose-500/15 text-rose-300"
                          : "bg-amber-500/15 text-amber-300"
                    }`}
                    data-testid="detail-status-badge"
                  >
                    {selectedRecord.status}
                  </span>
                </div>
                <div className="mt-1 text-xs text-zinc-400">
                  {formatDateTime(selectedRecord.createdAt)} · App:{" "}
                  <span className="text-zinc-200">
                    {selectedRecord.activeAppName ?? "Unknown"}
                  </span>
                </div>
              </div>

              <div className="flex flex-wrap items-center gap-2">
                <button
                  type="button"
                  onClick={() => openReprocessDrawer(selectedRecord)}
                  className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-400"
                  data-testid="open-reprocess-btn"
                >
                  <RotateCcw className="h-3.5 w-3.5" />
                  Reprocess...
                </button>
                <button
                  type="button"
                  onClick={() => void handleDeleteRecord(selectedRecord.id)}
                  className="inline-flex items-center gap-1.5 rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-1.5 text-xs font-medium text-rose-200 hover:bg-rose-500/20"
                  data-testid="delete-dictation-btn"
                >
                  <Trash2 className="h-3.5 w-3.5" />
                  Delete
                </button>
              </div>
            </div>

            {selectedRecord.errorMessage && (
              <div
                className="rounded-lg border border-rose-500/40 bg-rose-500/10 px-3 py-2 text-xs text-rose-200"
                data-testid="detail-error-message"
              >
                {selectedRecord.errorMessage}
              </div>
            )}

            {/* Metadata strip */}
            <div className="grid gap-2 text-xs sm:grid-cols-3">
              <div className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-2.5">
                <div className="text-[11px] text-zinc-500">STT Engine</div>
                <div className="mt-0.5 font-medium text-zinc-200">
                  {selectedRecord.sttProvider} / {selectedRecord.sttModel}
                </div>
                <div className="mt-0.5 text-[11px] text-zinc-400">
                  Latency: {selectedRecord.metrics.sttLatencyMs}ms
                </div>
              </div>
              <div className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-2.5">
                <div className="text-[11px] text-zinc-500">LLM Engine</div>
                <div className="mt-0.5 font-medium text-zinc-200">
                  {selectedRecord.llmProvider
                    ? `${selectedRecord.llmProvider} / ${selectedRecord.llmModel ?? "default"}`
                    : "None (Raw + Replacements)"}
                </div>
                <div className="mt-0.5 text-[11px] text-zinc-400">
                  Latency: {selectedRecord.metrics.llmLatencyMs}ms
                </div>
              </div>
              <div className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-2.5">
                <div className="text-[11px] text-zinc-500">Tokens &amp; Cost</div>
                <div className="mt-0.5 font-medium text-zinc-200">
                  {formatCost(selectedRecord.metrics.estimatedCostUsd)}
                </div>
                <div className="mt-0.5 text-[11px] text-zinc-400">
                  {selectedRecord.metrics.inputTokens ?? 0} in ·{" "}
                  {selectedRecord.metrics.outputTokens ?? 0} out
                </div>
              </div>
            </div>

            {/* Inline Audio Player */}
            <div className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="text-xs font-medium text-zinc-200">Saved Audio Replay</div>
                {selectedRecord.audioPath ? (
                  <button
                    type="button"
                    disabled={audioLoading}
                    onClick={() => void handleLoadAudio(selectedRecord)}
                    className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-1 text-xs text-zinc-100 hover:border-indigo-400 disabled:opacity-50"
                    data-testid="load-audio-btn"
                  >
                    <Play className="h-3.5 w-3.5" />
                    {audioLoading ? "Loading WAV..." : audioDataUri ? "Reload WAV" : "Load WAV Player"}
                  </button>
                ) : (
                  <span className="text-xs text-zinc-500">
                    Audio was deleted or disabled by retention policy.
                  </span>
                )}
              </div>
              {audioDataUri && (
                <audio
                  controls
                  src={audioDataUri}
                  className="mt-3 w-full"
                  data-testid="history-audio-player"
                />
              )}
            </div>

            {/* Reprocess Drawer */}
            {reprocessOpen && (
              <div
                className="space-y-3 rounded-xl border border-indigo-500/40 bg-indigo-500/5 p-4"
                data-testid="reprocess-drawer"
              >
                <div className="text-xs font-semibold text-indigo-200">
                  Reprocess Dictation (updates SQLite + FTS5 without pasting)
                </div>
                <div className="grid gap-3 sm:grid-cols-2">
                  <label className="block text-xs">
                    <span className="mb-1 block text-zinc-400">Target Mode</span>
                    <select
                      value={reprocessModeId}
                      onChange={(e) => setReprocessModeId(e.target.value)}
                      className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
                      data-testid="reprocess-mode-select"
                    >
                      {modes.map((mode) => (
                        <option key={mode.id} value={mode.id}>
                          {mode.name}
                        </option>
                      ))}
                    </select>
                  </label>
                  <label className="block text-xs">
                    <span className="mb-1 block text-zinc-400">Voice Model Override</span>
                    <select
                      value={reprocessVoiceChoice}
                      onChange={(e) => setReprocessVoiceChoice(e.target.value)}
                      className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
                      data-testid="reprocess-voice-select"
                    >
                      <option
                        value="keep-raw"
                        disabled={!selectedRecord.rawTranscript}
                      >
                        Keep existing raw transcript (LLM + Rules only)
                      </option>
                      {voiceChoices.map((option) => (
                        <option key={option.key} value={option.key}>
                          Re-transcribe: {option.label}
                        </option>
                      ))}
                    </select>
                  </label>
                </div>
                <div className="flex items-center gap-2">
                  <button
                    type="button"
                    disabled={reprocessBusy}
                    onClick={() => void handleRunReprocess()}
                    className="rounded-lg bg-indigo-500 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-400 disabled:opacity-50"
                    data-testid="run-reprocess-btn"
                  >
                    {reprocessBusy ? "Reprocessing..." : "Run Reprocess"}
                  </button>
                  <button
                    type="button"
                    onClick={() => setReprocessOpen(false)}
                    className="rounded-lg border border-zinc-700 px-3 py-1.5 text-xs text-zinc-300"
                    data-testid="cancel-reprocess-btn"
                  >
                    Cancel
                  </button>
                </div>
              </div>
            )}

            {/* Raw vs Processed Diff */}
            <div className="grid gap-4 md:grid-cols-2">
              <div className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5">
                <div className="mb-2 flex items-center justify-between">
                  <span className="text-xs font-medium text-zinc-300">Raw Transcript</span>
                  <button
                    type="button"
                    disabled={!selectedRecord.rawTranscript}
                    onClick={() => void handleCopyText("raw", selectedRecord.rawTranscript)}
                    className="inline-flex items-center gap-1 rounded border border-zinc-700 px-2 py-0.5 text-[11px] text-zinc-200 hover:border-zinc-500 disabled:opacity-40"
                    data-testid="copy-raw-btn"
                  >
                    {copiedField === "raw" ? (
                      <Check className="h-3 w-3 text-emerald-400" />
                    ) : (
                      <Copy className="h-3 w-3" />
                    )}
                    Copy Raw
                  </button>
                </div>
                <div
                  className="min-h-[100px] whitespace-pre-wrap text-xs leading-relaxed text-zinc-300"
                  data-testid="detail-raw-transcript"
                >
                  {diffTokens.rawTokens.length > 0 ? (
                    diffTokens.rawTokens.map((token, idx) => (
                      <span
                        key={`${idx}-${token.text}`}
                        className={
                          token.kind === "removed"
                            ? "rounded bg-rose-500/20 px-0.5 text-rose-200"
                            : ""
                        }
                      >
                        {token.text}{" "}
                      </span>
                    ))
                  ) : (
                    <span className="text-zinc-500">No raw transcript captured.</span>
                  )}
                </div>
              </div>

              <div className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5">
                <div className="mb-2 flex items-center justify-between">
                  <span className="text-xs font-medium text-zinc-300">Final Processed Text</span>
                  <button
                    type="button"
                    disabled={!selectedRecord.finalText}
                    onClick={() => void handleCopyText("final", selectedRecord.finalText)}
                    className="inline-flex items-center gap-1 rounded border border-zinc-700 px-2 py-0.5 text-[11px] text-zinc-200 hover:border-zinc-500 disabled:opacity-40"
                    data-testid="copy-final-btn"
                  >
                    {copiedField === "final" ? (
                      <Check className="h-3 w-3 text-emerald-400" />
                    ) : (
                      <Copy className="h-3 w-3" />
                    )}
                    Copy Final
                  </button>
                </div>
                <div
                  className="min-h-[100px] whitespace-pre-wrap text-xs leading-relaxed text-zinc-100"
                  data-testid="detail-final-text"
                >
                  {diffTokens.finalTokens.length > 0 ? (
                    diffTokens.finalTokens.map((token, idx) => (
                      <span
                        key={`${idx}-${token.text}`}
                        className={
                          token.kind === "added"
                            ? "rounded bg-emerald-500/20 px-0.5 text-emerald-200"
                            : ""
                        }
                      >
                        {token.text}{" "}
                      </span>
                    ))
                  ) : (
                    <span className="text-zinc-500">No final text produced.</span>
                  )}
                </div>
              </div>
            </div>
          </div>
        ) : (
          <div className="flex items-center justify-center rounded-xl border border-dashed border-zinc-800 bg-zinc-900/20 p-10 text-xs text-zinc-500">
            Select a dictation entry to inspect raw vs processed text, replay audio, or reprocess.
          </div>
        )}
      </div>
    </div>
  );
}
