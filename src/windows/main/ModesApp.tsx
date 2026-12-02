import { useEffect, useState } from "react";
import {
  Copy,
  Download,
  FileUp,
  Laptop,
  LoaderCircle,
  Plus,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import { exportModeJson, importModeJson, listRunningApps } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type {
  ActivationRule,
  EmailTone,
  LlmProviderKind,
  Mode,
  ProviderKind,
  SttProviderKind,
} from "@/types/ipc";

const SAFE_MODE_ID_RE = /^[a-z0-9_-]{1,128}$/;

const ICON_OPTIONS = [
  "mic",
  "message-circle",
  "mail",
  "notebook-pen",
  "sparkles",
  "code",
  "terminal",
  "briefcase",
];

const LOCAL_WHISPER_MODELS = [
  "whisper-tiny",
  "whisper-base",
  "whisper-small",
  "whisper-medium",
  "whisper-large-v3-turbo-q5",
  "whisper-large-v3-turbo-q8",
];

const LOCAL_PARAKEET_MODELS = [
  "parakeet-tdt-0.6b-v2-int8",
  "parakeet-tdt-0.6b-v3-int8",
];

function slugifyModeId(name: string): string {
  const slug = name
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 120);
  return slug || "custom-mode";
}

function uniqueModeId(base: string, existing: Mode[]): string {
  const stem = slugifyModeId(base);
  const taken = new Set(existing.map((mode) => mode.id));
  if (!taken.has(stem)) return stem;
  let index = 2;
  while (taken.has(`${stem}-${index}`)) {
    index += 1;
  }
  return `${stem}-${index}`;
}

function toSttKind(kind: ProviderKind): SttProviderKind {
  switch (kind) {
    case "localWhisper":
    case "localParakeet":
    case "openai":
    case "gemini":
    case "openaiCompat":
      return kind;
    default:
      return "openaiCompat";
  }
}

function toLlmKind(kind: ProviderKind): LlmProviderKind {
  switch (kind) {
    case "openai":
    case "anthropic":
    case "gemini":
    case "ollama":
    case "openaiCompat":
      return kind;
    default:
      return "openaiCompat";
  }
}

function emptyCustomMode(existing: Mode[]): Mode {
  return {
    id: uniqueModeId("custom-mode", existing),
    name: "Custom Mode",
    builtIn: false,
    icon: "sparkles",
    voiceModel: {
      providerId: "local-whisper",
      providerKind: "localWhisper",
      modelId: "whisper-large-v3-turbo-q5",
      language: "auto",
      translateToEnglish: false,
    },
    llmModel: null,
    systemPrompt: "Clean spoken dictation and preserve the speaker's intent.",
    context: {
      useActiveApp: true,
      useSelectedText: false,
    },
    activationRules: [],
  };
}

export function ModesApp() {
  const {
    modes,
    providers,
    settings,
    saveMode,
    deleteMode,
    setActiveMode,
    loadStorage,
  } = useAppStore();

  const [selectedId, setSelectedId] = useState<string | null>(() => modes[0]?.id ?? null);
  const [draft, setDraft] = useState<Mode>(() =>
    modes[0] ? structuredClone(modes[0]) : emptyCustomMode(modes),
  );
  const [isNew, setIsNew] = useState<boolean>(() => modes.length === 0);
  const [idEditedManually, setIdEditedManually] = useState(false);

  const [runningApps, setRunningApps] = useState<ActivationRule[]>([]);
  const [loadingApps, setLoadingApps] = useState(false);
  const [manualAppId, setManualAppId] = useState("");
  const [manualDisplayName, setManualDisplayName] = useState("");

  const [exportedJson, setExportedJson] = useState<string | null>(null);
  const [importOpen, setImportOpen] = useState(false);
  const [importJsonText, setImportJsonText] = useState("");

  const [saving, setSaving] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  useEffect(() => {
    if (!isNew && selectedId) {
      const current = modes.find((mode) => mode.id === selectedId);
      if (!current && modes.length > 0) {
        setSelectedId(modes[0].id);
        setDraft(structuredClone(modes[0]));
      }
    } else if (!isNew && !selectedId && modes.length > 0) {
      setSelectedId(modes[0].id);
      setDraft(structuredClone(modes[0]));
    }
  }, [modes, isNew, selectedId]);

  const sttProviders = [
    {
      id: "local-whisper",
      displayName: "Local Whisper (whisper.cpp)",
      kind: "localWhisper" as ProviderKind,
      defaultModel: "whisper-large-v3-turbo-q5",
    },
    {
      id: "local-parakeet",
      displayName: "Local Parakeet TDT (ONNX)",
      kind: "localParakeet" as ProviderKind,
      defaultModel: "parakeet-tdt-0.6b-v2-int8",
    },
    ...providers
      .filter(
        (provider) =>
          provider.capabilities.includes("stt") &&
          provider.id !== "local-whisper" &&
          provider.id !== "local-parakeet",
      )
      .map((provider) => ({
        id: provider.id,
        displayName: provider.displayName,
        kind: provider.kind,
        defaultModel: provider.defaultModel ?? "",
      })),
  ];

  const llmProviders = providers.filter((provider) => provider.capabilities.includes("llm"));

  function selectMode(mode: Mode) {
    setIsNew(false);
    setSelectedId(mode.id);
    setDraft(structuredClone(mode));
    setIdEditedManually(true);
    setExportedJson(null);
    setErrorMessage(null);
    setStatusMessage(null);
  }

  function handleCreateNew() {
    const next = emptyCustomMode(modes);
    setIsNew(true);
    setSelectedId(null);
    setDraft(next);
    setIdEditedManually(false);
    setExportedJson(null);
    setErrorMessage(null);
    setStatusMessage(null);
  }

  function handleDuplicate() {
    const baseId = uniqueModeId(`${draft.id}-copy`, modes);
    setIsNew(true);
    setSelectedId(null);
    setDraft({
      ...structuredClone(draft),
      id: baseId,
      name: `${draft.name} Copy`,
      builtIn: false,
    });
    setIdEditedManually(false);
    setExportedJson(null);
    setErrorMessage(null);
    setStatusMessage("Duplicated Mode into a new draft — click Save Mode to persist.");
  }

  async function handleSave(event: React.FormEvent) {
    event.preventDefault();
    const trimmedId = draft.id.trim();
    const trimmedName = draft.name.trim();
    if (!SAFE_MODE_ID_RE.test(trimmedId)) {
      setErrorMessage("Mode ID must use 1–128 lowercase letters, digits, '-' or '_'.");
      return;
    }
    if (isNew && modes.some((mode) => mode.id === trimmedId)) {
      setErrorMessage(`Mode ID '${trimmedId}' already exists.`);
      return;
    }
    if (!trimmedName) {
      setErrorMessage("Mode name is required.");
      return;
    }
    if (!draft.voiceModel.modelId.trim()) {
      setErrorMessage("Voice model ID is required.");
      return;
    }
    if (draft.llmModel && !draft.llmModel.modelId.trim()) {
      setErrorMessage("LLM model ID is required when LLM post-processing is enabled.");
      return;
    }

    setSaving(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const payload: Mode = {
        ...draft,
        id: trimmedId,
        name: trimmedName,
        voiceModel: {
          ...draft.voiceModel,
          modelId: draft.voiceModel.modelId.trim(),
          language: draft.voiceModel.language.trim() || "auto",
        },
        llmModel: draft.llmModel
          ? {
              ...draft.llmModel,
              modelId: draft.llmModel.modelId.trim(),
            }
          : null,
      };
      const saved = await saveMode(payload);
      setIsNew(false);
      setSelectedId(saved.id);
      setDraft(structuredClone(saved));
      setStatusMessage(`Saved Mode '${saved.name}'.`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  }

  async function handleDelete() {
    if (isNew || !selectedId || draft.builtIn) return;
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      await deleteMode(selectedId);
      setStatusMessage(`Deleted Mode '${draft.name}'.`);
      setSelectedId(null);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleSetActive(modeId: string) {
    setErrorMessage(null);
    try {
      await setActiveMode(modeId);
      setStatusMessage(`Active Mode set to '${modeId}'.`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleRefreshRunningApps() {
    setLoadingApps(true);
    setErrorMessage(null);
    try {
      const apps = await listRunningApps();
      setRunningApps(apps);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setLoadingApps(false);
    }
  }

  function addActivationRule(rule: ActivationRule) {
    const cleanId = rule.appId.trim();
    const cleanName = rule.displayName.trim() || cleanId;
    if (!cleanId) return;
    if (
      draft.activationRules.some(
        (existing) => existing.appId.toLowerCase() === cleanId.toLowerCase(),
      )
    ) {
      return;
    }
    setDraft((current) => ({
      ...current,
      activationRules: [...current.activationRules, { appId: cleanId, displayName: cleanName }],
    }));
  }

  function removeActivationRule(appId: string) {
    setDraft((current) => ({
      ...current,
      activationRules: current.activationRules.filter((rule) => rule.appId !== appId),
    }));
  }

  async function handleExportJson() {
    if (isNew || !selectedId) return;
    setErrorMessage(null);
    try {
      const json = await exportModeJson(selectedId);
      setExportedJson(json);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleImportJson() {
    if (!importJsonText.trim()) {
      setErrorMessage("Paste Mode JSON before importing.");
      return;
    }
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const imported = await importModeJson(importJsonText);
      await loadStorage();
      setImportOpen(false);
      setImportJsonText("");
      selectMode(imported);
      setStatusMessage(`Imported Mode '${imported.name}' (${imported.id}).`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleImportFile(event: React.ChangeEvent<HTMLInputElement>) {
    const file = event.target.files?.[0];
    if (!file) return;
    const text = await file.text();
    setImportJsonText(text);
    event.target.value = "";
  }

  const sttSuggestions =
    draft.voiceModel.providerKind === "localWhisper"
      ? LOCAL_WHISPER_MODELS
      : draft.voiceModel.providerKind === "localParakeet"
        ? LOCAL_PARAKEET_MODELS
        : ["gpt-4o-mini-transcribe", "gpt-4o-transcribe", "whisper-1", "gemini-2.5-flash"];

  return (
    <div className="space-y-6 max-w-5xl" data-testid="modes-view">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={handleCreateNew}
            data-testid="new-mode-btn"
            className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-500 px-3 py-2 text-xs font-medium text-white hover:bg-indigo-400"
          >
            <Plus className="h-3.5 w-3.5" />
            <span>New Mode</span>
          </button>
          <button
            type="button"
            onClick={() => setImportOpen((open) => !open)}
            data-testid="toggle-import-mode-btn"
            className="inline-flex items-center gap-1.5 rounded-lg bg-zinc-800 px-3 py-2 text-xs font-medium text-zinc-200 hover:bg-zinc-700"
          >
            <FileUp className="h-3.5 w-3.5" />
            <span>Import JSON</span>
          </button>
        </div>
        <div className="text-xs text-zinc-400">
          Active Mode:{" "}
          <span className="font-medium text-zinc-100">{settings?.activeModeId ?? "—"}</span>
        </div>
      </div>

      {importOpen && (
        <div
          className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4 space-y-3"
          data-testid="import-mode-panel"
        >
          <div className="flex flex-wrap items-center justify-between gap-2">
            <h3 className="text-xs font-medium text-zinc-200">Import Mode from JSON</h3>
            <label className="cursor-pointer rounded-md bg-zinc-800 px-2.5 py-1 text-[11px] text-zinc-300 hover:bg-zinc-700">
              <span>Load .json file</span>
              <input type="file" accept=".json,application/json" onChange={handleImportFile} className="hidden" />
            </label>
          </div>
          <textarea
            rows={5}
            value={importJsonText}
            onChange={(event) => setImportJsonText(event.target.value)}
            placeholder='{"id":"custom","name":"Code Review",...}'
            data-testid="import-mode-textarea"
            className="w-full rounded-lg border border-zinc-800 bg-zinc-950 p-3 font-mono text-[11px] text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
          />
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => void handleImportJson()}
              data-testid="confirm-import-mode-btn"
              className="rounded-lg bg-indigo-500 px-3 py-1.5 text-xs font-medium text-white hover:bg-indigo-400"
            >
              Import Mode
            </button>
            <button
              type="button"
              onClick={() => setImportOpen(false)}
              className="rounded-lg bg-zinc-800 px-3 py-1.5 text-xs text-zinc-300 hover:bg-zinc-700"
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.6fr)]">
        <section className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4 space-y-2.5">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-medium text-zinc-200">Configured Modes</h2>
            <span className="rounded-full bg-zinc-800 px-2 py-0.5 text-[11px] text-zinc-300">
              {modes.length}
            </span>
          </div>
          <div className="space-y-2" data-testid="modes-list">
            {modes.map((mode) => {
              const selected = !isNew && selectedId === mode.id;
              const isActive = settings?.activeModeId === mode.id;
              return (
                <button
                  key={mode.id}
                  type="button"
                  onClick={() => selectMode(mode)}
                  data-testid={`mode-card-${mode.id}`}
                  className={`w-full rounded-lg border p-3 text-left transition-colors ${
                    selected
                      ? "border-indigo-500/70 bg-indigo-500/10"
                      : "border-zinc-800/90 bg-zinc-950/60 hover:border-zinc-700 hover:bg-zinc-900/70"
                  }`}
                >
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <span className="truncate text-sm font-medium text-zinc-100">
                          {mode.name}
                        </span>
                        {isActive && (
                          <span className="rounded-full bg-emerald-500/15 px-2 py-0.5 text-[10px] font-medium text-emerald-400">
                            Active
                          </span>
                        )}
                      </div>
                      <div className="mt-0.5 text-[11px] text-zinc-500">
                        <code>{mode.id}</code> · {mode.builtIn ? "Built-in" : "Custom"}
                      </div>
                    </div>
                  </div>
                  <div className="mt-2 flex flex-wrap gap-1.5 text-[10px] text-zinc-400">
                    <span className="rounded bg-zinc-900 px-1.5 py-0.5">
                      STT: {mode.voiceModel.modelId}
                    </span>
                    <span className="rounded bg-zinc-900 px-1.5 py-0.5">
                      {mode.llmModel ? `LLM: ${mode.llmModel.modelId}` : "No LLM"}
                    </span>
                    {mode.activationRules.length > 0 && (
                      <span className="rounded bg-indigo-500/15 px-1.5 py-0.5 text-indigo-300">
                        {mode.activationRules.length} app rule
                        {mode.activationRules.length === 1 ? "" : "s"}
                      </span>
                    )}
                  </div>
                </button>
              );
            })}
          </div>
        </section>

        <section className="space-y-4">
          <form
            onSubmit={handleSave}
            className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 space-y-4"
            data-testid="mode-editor-form"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <h2 className="text-sm font-medium text-zinc-200">
                {isNew ? "New Custom Mode" : `Edit ${draft.name}`}
              </h2>
              <div className="flex flex-wrap items-center gap-1.5">
                {!isNew && (
                  <>
                    <button
                      type="button"
                      onClick={() => void handleSetActive(draft.id)}
                      disabled={settings?.activeModeId === draft.id}
                      data-testid="set-active-mode-btn"
                      className="rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] font-medium text-zinc-200 hover:bg-zinc-700 disabled:opacity-40"
                    >
                      {settings?.activeModeId === draft.id ? "Active Mode" : "Set Active"}
                    </button>
                    <button
                      type="button"
                      onClick={handleDuplicate}
                      data-testid="duplicate-mode-btn"
                      className="inline-flex items-center gap-1 rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] font-medium text-zinc-200 hover:bg-zinc-700"
                    >
                      <Copy className="h-3 w-3" />
                      <span>Duplicate</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => void handleExportJson()}
                      data-testid="export-mode-btn"
                      className="inline-flex items-center gap-1 rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] font-medium text-zinc-200 hover:bg-zinc-700"
                    >
                      <Download className="h-3 w-3" />
                      <span>Export JSON</span>
                    </button>
                    {!draft.builtIn && (
                      <button
                        type="button"
                        onClick={() => void handleDelete()}
                        data-testid="delete-mode-btn"
                        className="inline-flex items-center gap-1 rounded-md border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-[11px] font-medium text-rose-300 hover:bg-rose-500/10"
                      >
                        <Trash2 className="h-3 w-3" />
                        <span>Delete</span>
                      </button>
                    )}
                  </>
                )}
              </div>
            </div>

            <div className="grid gap-3 sm:grid-cols-3">
              <label className="block space-y-1 text-xs">
                <span className="text-zinc-400">Name</span>
                <input
                  type="text"
                  value={draft.name}
                  onChange={(event) => {
                    const name = event.target.value;
                    setDraft((current) => ({
                      ...current,
                      name,
                      id:
                        isNew && !idEditedManually
                          ? uniqueModeId(name, modes)
                          : current.id,
                    }));
                  }}
                  data-testid="mode-name-input"
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                />
              </label>

              <label className="block space-y-1 text-xs">
                <span className="text-zinc-400">Mode ID</span>
                <input
                  type="text"
                  value={draft.id}
                  disabled={!isNew}
                  onChange={(event) => {
                    setIdEditedManually(true);
                    setDraft((current) => ({ ...current, id: event.target.value.toLowerCase() }));
                  }}
                  data-testid="mode-id-input"
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 font-mono text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none disabled:text-zinc-500"
                />
              </label>

              <label className="block space-y-1 text-xs">
                <span className="text-zinc-400">Icon</span>
                <select
                  value={draft.icon}
                  onChange={(event) =>
                    setDraft((current) => ({ ...current, icon: event.target.value }))
                  }
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                >
                  {ICON_OPTIONS.map((icon) => (
                    <option key={icon} value={icon}>
                      {icon}
                    </option>
                  ))}
                  {!ICON_OPTIONS.includes(draft.icon) && (
                    <option value={draft.icon}>{draft.icon}</option>
                  )}
                </select>
              </label>
            </div>

            <div className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-3.5 space-y-3">
              <div className="text-xs font-medium text-zinc-200">Stage 1 · Voice Model (STT)</div>
              <div className="grid gap-3 sm:grid-cols-2">
                <label className="block space-y-1 text-xs">
                  <span className="text-zinc-400">STT Provider</span>
                  <select
                    value={draft.voiceModel.providerId}
                    onChange={(event) => {
                      const nextId = event.target.value;
                      const found = sttProviders.find((item) => item.id === nextId);
                      setDraft((current) => ({
                        ...current,
                        voiceModel: {
                          ...current.voiceModel,
                          providerId: nextId,
                          providerKind: found ? toSttKind(found.kind) : current.voiceModel.providerKind,
                          modelId: found?.defaultModel || current.voiceModel.modelId,
                        },
                      }));
                    }}
                    data-testid="mode-stt-provider-select"
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                  >
                    {sttProviders.map((provider) => (
                      <option key={provider.id} value={provider.id}>
                        {provider.displayName}
                      </option>
                    ))}
                    {!sttProviders.some((p) => p.id === draft.voiceModel.providerId) && (
                      <option value={draft.voiceModel.providerId}>
                        {draft.voiceModel.providerId} (unconfigured)
                      </option>
                    )}
                  </select>
                </label>

                <label className="block space-y-1 text-xs">
                  <span className="text-zinc-400">STT Model ID</span>
                  <input
                    type="text"
                    list="mode-stt-model-suggestions"
                    value={draft.voiceModel.modelId}
                    onChange={(event) =>
                      setDraft((current) => ({
                        ...current,
                        voiceModel: { ...current.voiceModel, modelId: event.target.value },
                      }))
                    }
                    data-testid="mode-stt-model-input"
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                  />
                  <datalist id="mode-stt-model-suggestions">
                    {sttSuggestions.map((modelId) => (
                      <option key={modelId} value={modelId} />
                    ))}
                  </datalist>
                </label>

                <label className="block space-y-1 text-xs">
                  <span className="text-zinc-400">Language (ISO-639-1 or &quot;auto&quot;)</span>
                  <input
                    type="text"
                    value={draft.voiceModel.language}
                    onChange={(event) =>
                      setDraft((current) => ({
                        ...current,
                        voiceModel: { ...current.voiceModel, language: event.target.value },
                      }))
                    }
                    data-testid="mode-language-input"
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                  />
                </label>

                <div className="flex items-end pb-1">
                  <label className="flex items-center gap-2 text-xs text-zinc-300">
                    <input
                      type="checkbox"
                      checked={draft.voiceModel.translateToEnglish}
                      onChange={(event) =>
                        setDraft((current) => ({
                          ...current,
                          voiceModel: {
                            ...current.voiceModel,
                            translateToEnglish: event.target.checked,
                          },
                        }))
                      }
                      className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                    />
                    <span>Translate spoken audio to English</span>
                  </label>
                </div>
              </div>
            </div>

            <div className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-3.5 space-y-3">
              <div className="text-xs font-medium text-zinc-200">
                Stage 2 · LLM Post-Processing
              </div>
              <div className="grid gap-3 sm:grid-cols-2">
                <label className="block space-y-1 text-xs">
                  <span className="text-zinc-400">LLM Provider</span>
                  <select
                    value={draft.llmModel?.providerId ?? ""}
                    onChange={(event) => {
                      const nextId = event.target.value;
                      if (!nextId) {
                        setDraft((current) => ({ ...current, llmModel: null }));
                        return;
                      }
                      const found = llmProviders.find((item) => item.id === nextId);
                      setDraft((current) => ({
                        ...current,
                        llmModel: {
                          providerId: nextId,
                          providerKind: found
                            ? toLlmKind(found.kind)
                            : current.llmModel?.providerKind ?? "openai",
                          modelId: found?.defaultModel || current.llmModel?.modelId || "gpt-4.1-mini",
                        },
                      }));
                    }}
                    data-testid="mode-llm-provider-select"
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                  >
                    <option value="">None (Raw STT + Replacements only)</option>
                    {llmProviders.map((provider) => (
                      <option key={provider.id} value={provider.id}>
                        {provider.displayName}
                      </option>
                    ))}
                    {draft.llmModel &&
                      !llmProviders.some((p) => p.id === draft.llmModel?.providerId) && (
                        <option value={draft.llmModel.providerId}>
                          {draft.llmModel.providerId} (not yet configured in Providers)
                        </option>
                      )}
                  </select>
                </label>

                {draft.llmModel && (
                  <label className="block space-y-1 text-xs">
                    <span className="text-zinc-400">LLM Model ID</span>
                    <input
                      type="text"
                      value={draft.llmModel.modelId}
                      onChange={(event) =>
                        setDraft((current) => ({
                          ...current,
                          llmModel: current.llmModel
                            ? { ...current.llmModel, modelId: event.target.value }
                            : null,
                        }))
                      }
                      data-testid="mode-llm-model-input"
                      className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                    />
                  </label>
                )}
              </div>

              <label className="block space-y-1 text-xs">
                <span className="text-zinc-400">System Prompt</span>
                <textarea
                  rows={4}
                  value={draft.systemPrompt}
                  onChange={(event) =>
                    setDraft((current) => ({ ...current, systemPrompt: event.target.value }))
                  }
                  data-testid="mode-system-prompt-input"
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 p-2.5 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                />
              </label>

              <div className="grid gap-3 sm:grid-cols-3">
                <label className="block space-y-1 text-xs">
                  <span className="text-zinc-400">Tone</span>
                  <select
                    value={draft.tone ?? ""}
                    onChange={(event) => {
                      const val = event.target.value as EmailTone | "";
                      setDraft((current) => {
                        const next = { ...current };
                        if (val) {
                          next.tone = val;
                        } else {
                          delete next.tone;
                        }
                        return next;
                      });
                    }}
                    data-testid="mode-tone-select"
                    className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                  >
                    <option value="">Default</option>
                    <option value="casual">Casual</option>
                    <option value="neutral">Neutral</option>
                    <option value="formal">Formal</option>
                  </select>
                </label>

                <label className="flex items-center gap-2 pt-4 text-xs text-zinc-300">
                  <input
                    type="checkbox"
                    checked={draft.context.useActiveApp}
                    onChange={(event) =>
                      setDraft((current) => ({
                        ...current,
                        context: { ...current.context, useActiveApp: event.target.checked },
                      }))
                    }
                    data-testid="mode-use-active-app"
                    className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                  />
                  <span>Use Active App</span>
                </label>

                <label className="flex items-center gap-2 pt-4 text-xs text-zinc-300">
                  <input
                    type="checkbox"
                    checked={draft.context.useSelectedText}
                    onChange={(event) =>
                      setDraft((current) => ({
                        ...current,
                        context: { ...current.context, useSelectedText: event.target.checked },
                      }))
                    }
                    data-testid="mode-use-selected-text"
                    className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                  />
                  <span>Use Selected Text</span>
                </label>
              </div>
            </div>

            <div className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-3.5 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex items-center gap-1.5 text-xs font-medium text-zinc-200">
                  <Laptop className="h-3.5 w-3.5 text-indigo-400" />
                  <span>App Auto-Activation Rules</span>
                </div>
                <button
                  type="button"
                  onClick={() => void handleRefreshRunningApps()}
                  disabled={loadingApps}
                  data-testid="refresh-running-apps-btn"
                  className="inline-flex items-center gap-1 rounded-md bg-zinc-800 px-2.5 py-1 text-[11px] font-medium text-zinc-200 hover:bg-zinc-700 disabled:opacity-50"
                >
                  {loadingApps ? (
                    <LoaderCircle className="h-3 w-3 animate-spin" />
                  ) : (
                    <RefreshCw className="h-3 w-3" />
                  )}
                  <span>Pick Running App</span>
                </button>
              </div>

              {draft.activationRules.length > 0 ? (
                <div className="flex flex-wrap gap-1.5" data-testid="activation-rules-list">
                  {draft.activationRules.map((rule) => (
                    <span
                      key={rule.appId}
                      className="inline-flex items-center gap-1.5 rounded-full bg-indigo-500/15 px-2.5 py-1 text-[11px] text-indigo-200"
                    >
                      <span>{rule.displayName}</span>
                      <code className="text-[10px] text-indigo-300/80">({rule.appId})</code>
                      <button
                        type="button"
                        onClick={() => removeActivationRule(rule.appId)}
                        aria-label={`Remove ${rule.appId}`}
                        className="rounded-full p-0.5 hover:bg-indigo-500/30"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    </span>
                  ))}
                </div>
              ) : (
                <p className="text-[11px] text-zinc-500">
                  No auto-activation apps bound. Add apps below to activate this Mode automatically
                  when dictating inside them.
                </p>
              )}

              {runningApps.length > 0 && (
                <div className="space-y-1.5" data-testid="running-apps-picker">
                  <div className="text-[11px] text-zinc-400">Running applications (click to add):</div>
                  <div className="flex flex-wrap gap-1.5">
                    {runningApps.map((app) => {
                      const added = draft.activationRules.some(
                        (rule) => rule.appId.toLowerCase() === app.appId.toLowerCase(),
                      );
                      return (
                        <button
                          key={app.appId}
                          type="button"
                          disabled={added}
                          onClick={() => addActivationRule(app)}
                          data-testid={`pick-app-${app.appId}`}
                          className="rounded-md border border-zinc-800 bg-zinc-900 px-2 py-1 text-[11px] text-zinc-200 hover:border-indigo-500/60 disabled:opacity-40"
                        >
                          + {app.displayName}{" "}
                          <span className="text-zinc-500">({app.appId})</span>
                        </button>
                      );
                    })}
                  </div>
                </div>
              )}

              <div className="grid gap-2 sm:grid-cols-[minmax(0,1fr)_minmax(0,1fr)_auto]">
                <input
                  type="text"
                  value={manualAppId}
                  onChange={(event) => setManualAppId(event.target.value)}
                  placeholder="App ID (e.g. slack or com.tinyspeck.slackmacgap)"
                  data-testid="manual-app-id-input"
                  className="rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
                />
                <input
                  type="text"
                  value={manualDisplayName}
                  onChange={(event) => setManualDisplayName(event.target.value)}
                  placeholder="Display Name (e.g. Slack)"
                  data-testid="manual-app-name-input"
                  className="rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
                />
                <button
                  type="button"
                  onClick={() => {
                    addActivationRule({
                      appId: manualAppId,
                      displayName: manualDisplayName,
                    });
                    setManualAppId("");
                    setManualDisplayName("");
                  }}
                  disabled={!manualAppId.trim()}
                  data-testid="add-manual-app-btn"
                  className="rounded-lg bg-zinc-800 px-3 py-1.5 text-xs font-medium text-zinc-200 hover:bg-zinc-700 disabled:opacity-40"
                >
                  Add Rule
                </button>
              </div>
            </div>

            <div className="flex items-center gap-2 pt-1">
              <button
                type="submit"
                disabled={saving}
                data-testid="save-mode-btn"
                className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-500 px-3.5 py-2 text-xs font-medium text-white hover:bg-indigo-400 disabled:opacity-50"
              >
                {saving && <LoaderCircle className="h-3.5 w-3.5 animate-spin" />}
                <span>Save Mode</span>
              </button>
            </div>
          </form>

          {exportedJson && (
            <div
              className="rounded-xl border border-zinc-800 bg-zinc-900/60 p-4 space-y-2"
              data-testid="exported-mode-json"
            >
              <div className="flex items-center justify-between">
                <span className="text-xs font-medium text-zinc-200">Exported Mode JSON</span>
                <button
                  type="button"
                  onClick={() => {
                    void navigator.clipboard?.writeText(exportedJson);
                    setStatusMessage("Copied Mode JSON to clipboard.");
                  }}
                  className="rounded bg-zinc-800 px-2 py-1 text-[11px] text-zinc-200 hover:bg-zinc-700"
                >
                  Copy JSON
                </button>
              </div>
              <textarea
                readOnly
                rows={7}
                value={exportedJson}
                className="w-full rounded-lg border border-zinc-800 bg-zinc-950 p-2.5 font-mono text-[11px] text-zinc-300"
              />
            </div>
          )}

          {statusMessage && (
            <p className="text-xs text-emerald-400" role="status" data-testid="modes-status">
              {statusMessage}
            </p>
          )}
          {errorMessage && (
            <p className="text-xs text-rose-400" role="alert" data-testid="modes-error">
              {errorMessage}
            </p>
          )}
        </section>
      </div>
    </div>
  );
}
