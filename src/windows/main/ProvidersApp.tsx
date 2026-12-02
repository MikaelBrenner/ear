import { useEffect, useState } from "react";
import {
  CheckCircle2,
  KeyRound,
  LoaderCircle,
  Plus,
  RefreshCw,
  Server,
  Trash2,
  Wifi,
  XCircle,
} from "lucide-react";
import { discoverOllamaModels, testProviderConnection } from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type {
  ProviderCapability,
  ProviderConfig,
  ProviderConnectionResult,
  ProviderKind,
} from "@/types/ipc";

interface ProviderTemplate {
  key: string;
  label: string;
  singletonId?: string;
  id: string;
  displayName: string;
  kind: ProviderKind;
  capabilities: ProviderCapability[];
  baseUrl: string;
  defaultModel: string;
  requiresApiKey: boolean;
  description: string;
}

interface ProviderDraft {
  id: string;
  displayName: string;
  kind: ProviderKind;
  capabilities: ProviderCapability[];
  baseUrl: string;
  defaultModel: string;
  requiresApiKey: boolean;
}

const PROVIDER_TEMPLATES: ProviderTemplate[] = [
  {
    key: "openai",
    label: "OpenAI",
    singletonId: "openai",
    id: "openai",
    displayName: "OpenAI",
    kind: "openai",
    capabilities: ["stt", "llm"],
    baseUrl: "",
    defaultModel: "gpt-4.1-mini",
    requiresApiKey: true,
    description: "STT + LLM (gpt-4.1-mini, gpt-4o-mini-transcribe)",
  },
  {
    key: "anthropic",
    label: "Anthropic",
    singletonId: "anthropic",
    id: "anthropic",
    displayName: "Anthropic",
    kind: "anthropic",
    capabilities: ["llm"],
    baseUrl: "",
    defaultModel: "claude-haiku-4-5",
    requiresApiKey: true,
    description: "LLM only (claude-haiku-4-5, claude-sonnet-4-5)",
  },
  {
    key: "gemini",
    label: "Gemini",
    singletonId: "gemini",
    id: "gemini",
    displayName: "Gemini",
    kind: "gemini",
    capabilities: ["stt", "llm"],
    baseUrl: "",
    defaultModel: "gemini-2.5-flash",
    requiresApiKey: true,
    description: "STT + LLM (gemini-2.5-flash)",
  },
  {
    key: "ollama",
    label: "Ollama",
    singletonId: "ollama",
    id: "ollama",
    displayName: "Ollama",
    kind: "ollama",
    capabilities: ["llm"],
    baseUrl: "http://localhost:11434",
    defaultModel: "llama3.2:3b",
    requiresApiKey: false,
    description: "Local LLM server with model discovery",
  },
  {
    key: "custom-stt",
    label: "Custom STT",
    id: "custom-stt",
    displayName: "Custom OpenAI-Compat STT",
    kind: "openaiCompat",
    capabilities: ["stt"],
    baseUrl: "",
    defaultModel: "",
    requiresApiKey: false,
    description: "Custom OpenAI-compatible /audio/transcriptions endpoint",
  },
  {
    key: "custom-llm",
    label: "Custom LLM",
    id: "custom-llm",
    displayName: "Custom OpenAI-Compat LLM",
    kind: "openaiCompat",
    capabilities: ["llm"],
    baseUrl: "",
    defaultModel: "",
    requiresApiKey: false,
    description: "Custom OpenAI-compatible /chat/completions endpoint",
  },
];

const KIND_LABELS: Record<ProviderKind, string> = {
  openai: "OpenAI",
  anthropic: "Anthropic",
  gemini: "Gemini",
  ollama: "Ollama",
  openaiCompat: "OpenAI-Compatible",
  localWhisper: "Local Whisper",
  localParakeet: "Local Parakeet",
};

const BASE_URL_PLACEHOLDERS: Record<ProviderKind, string> = {
  openai: "https://api.openai.com/v1 (optional)",
  anthropic: "https://api.anthropic.com/v1 (optional)",
  gemini: "https://generativelanguage.googleapis.com/v1beta (optional)",
  ollama: "http://localhost:11434",
  openaiCompat: "https://your-endpoint.example/v1 (required)",
  localWhisper: "Local engine (no URL)",
  localParakeet: "Local engine (no URL)",
};

const SAFE_PROVIDER_ID_RE = /^[a-z0-9_-]{1,128}$/;

function slugifyProviderId(input: string): string {
  const slug = input
    .toLowerCase()
    .replace(/[^a-z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, 128);
  return slug || "provider";
}

function uniqueProviderId(base: string, existing: ProviderConfig[]): string {
  const stem = slugifyProviderId(base);
  const taken = new Set(existing.map((provider) => provider.id));
  if (!taken.has(stem)) {
    return stem;
  }
  let suffix = 2;
  while (taken.has(`${stem}-${suffix}`)) {
    suffix += 1;
  }
  return `${stem}-${suffix}`;
}

function draftFromProvider(provider: ProviderConfig): ProviderDraft {
  return {
    id: provider.id,
    displayName: provider.displayName,
    kind: provider.kind,
    capabilities: [...provider.capabilities],
    baseUrl: provider.baseUrl ?? "",
    defaultModel: provider.defaultModel ?? "",
    requiresApiKey: provider.requiresApiKey,
  };
}

function draftFromTemplate(
  template: ProviderTemplate,
  existing: ProviderConfig[],
): ProviderDraft {
  return {
    id: uniqueProviderId(template.id, existing),
    displayName: template.displayName,
    kind: template.kind,
    capabilities: [...template.capabilities],
    baseUrl: template.baseUrl,
    defaultModel: template.defaultModel,
    requiresApiKey: template.requiresApiKey,
  };
}

function validateBaseUrl(value: string): string | null {
  let parsed: URL;
  try {
    parsed = new URL(value);
  } catch {
    return "Base URL must be a valid HTTP or HTTPS URL.";
  }
  if (parsed.protocol !== "http:" && parsed.protocol !== "https:") {
    return "Base URL must use http:// or https://.";
  }
  if (parsed.username || parsed.password) {
    return "Base URL must not embed credentials.";
  }
  if (parsed.search || parsed.hash) {
    return "Base URL must not contain query parameters or fragments.";
  }
  return null;
}

function isSameDraft(draft: ProviderDraft, saved: ProviderConfig | undefined): boolean {
  if (!saved) return false;
  const normalizedBase = draft.baseUrl.trim() || undefined;
  const normalizedModel = draft.defaultModel.trim() || undefined;
  const savedCaps = [...saved.capabilities].sort().join(",");
  const draftCaps = [...draft.capabilities].sort().join(",");
  return (
    draft.id === saved.id &&
    draft.displayName.trim() === saved.displayName &&
    draft.kind === saved.kind &&
    draftCaps === savedCaps &&
    normalizedBase === (saved.baseUrl?.trim() || undefined) &&
    normalizedModel === (saved.defaultModel?.trim() || undefined) &&
    draft.requiresApiKey === saved.requiresApiKey
  );
}

export function ProvidersApp() {
  const { providers, saveProvider, setProviderApiKey, deleteProviderApiKey } = useAppStore();

  const [selectedId, setSelectedId] = useState<string | null>(() => providers[0]?.id ?? null);
  const [draft, setDraft] = useState<ProviderDraft>(() =>
    providers[0]
      ? draftFromProvider(providers[0])
      : draftFromTemplate(PROVIDER_TEMPLATES[0], providers),
  );
  const [isNew, setIsNew] = useState<boolean>(() => providers.length === 0);
  const [idEditedManually, setIdEditedManually] = useState(false);

  const [apiKeyInput, setApiKeyInput] = useState("");
  const [saving, setSaving] = useState(false);
  const [keyBusy, setKeyBusy] = useState(false);
  const [testing, setTesting] = useState(false);
  const [discovering, setDiscovering] = useState(false);

  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);
  const [connectionResult, setConnectionResult] = useState<ProviderConnectionResult | null>(null);
  const [discoveredModels, setDiscoveredModels] = useState<string[]>([]);
  const [discoveryError, setDiscoveryError] = useState<string | null>(null);

  const savedProvider = !isNew
    ? providers.find((provider) => provider.id === selectedId)
    : undefined;
  const isDirty = isNew || !isSameDraft(draft, savedProvider);

  useEffect(() => {
    if (!isNew && selectedId) {
      const existing = providers.find((provider) => provider.id === selectedId);
      if (!existing && providers.length > 0) {
        setSelectedId(providers[0].id);
        setDraft(draftFromProvider(providers[0]));
      }
    } else if (!isNew && !selectedId && providers.length > 0) {
      setSelectedId(providers[0].id);
      setDraft(draftFromProvider(providers[0]));
    }
  }, [providers, isNew, selectedId]);

  function clearFeedback() {
    setStatusMessage(null);
    setErrorMessage(null);
    setConnectionResult(null);
    setDiscoveryError(null);
  }

  function selectExisting(provider: ProviderConfig, message?: string) {
    setIsNew(false);
    setSelectedId(provider.id);
    setDraft(draftFromProvider(provider));
    setIdEditedManually(true);
    setApiKeyInput("");
    setDiscoveredModels([]);
    clearFeedback();
    if (message) {
      setStatusMessage(message);
    }
  }

  function applyTemplate(template: ProviderTemplate) {
    if (template.singletonId) {
      const existing = providers.find((provider) => provider.id === template.singletonId);
      if (existing) {
        selectExisting(
          existing,
          `${existing.displayName} is already configured — loaded existing entry.`,
        );
        return;
      }
    }
    setIsNew(true);
    setSelectedId(null);
    setDraft(draftFromTemplate(template, providers));
    setIdEditedManually(false);
    setApiKeyInput("");
    setDiscoveredModels([]);
    clearFeedback();
  }

  function toggleCapability(capability: ProviderCapability) {
    setDraft((current) => {
      const exists = current.capabilities.includes(capability);
      const next = exists
        ? current.capabilities.filter((item) => item !== capability)
        : [...current.capabilities, capability];
      return { ...current, capabilities: next };
    });
  }

  function validateDraft(): string | null {
    const trimmedId = draft.id.trim();
    if (!SAFE_PROVIDER_ID_RE.test(trimmedId)) {
      return "Provider ID must use 1–128 lowercase letters, digits, '-' or '_'.";
    }
    if (isNew && providers.some((provider) => provider.id === trimmedId)) {
      return `Provider ID '${trimmedId}' already exists.`;
    }
    if (!draft.displayName.trim()) {
      return "Display name is required.";
    }
    if (draft.capabilities.length === 0) {
      return "Select at least one capability (STT or LLM).";
    }
    const trimmedUrl = draft.baseUrl.trim();
    if (draft.kind === "openaiCompat" && !trimmedUrl) {
      return "Base URL is required for custom OpenAI-compatible providers.";
    }
    if (trimmedUrl) {
      const urlError = validateBaseUrl(trimmedUrl);
      if (urlError) return urlError;
    }
    if (draft.kind === "openaiCompat" && !draft.defaultModel.trim()) {
      return "Default model is required for custom OpenAI-compatible providers.";
    }
    return null;
  }

  async function persistCurrentDraft(): Promise<ProviderConfig | null> {
    const validationError = validateDraft();
    if (validationError) {
      setErrorMessage(validationError);
      setStatusMessage(null);
      return null;
    }

    const payload: ProviderConfig = {
      id: draft.id.trim(),
      displayName: draft.displayName.trim(),
      kind: draft.kind,
      capabilities: [...draft.capabilities],
      ...(draft.baseUrl.trim() ? { baseUrl: draft.baseUrl.trim() } : {}),
      ...(draft.defaultModel.trim() ? { defaultModel: draft.defaultModel.trim() } : {}),
      requiresApiKey: draft.requiresApiKey,
      hasApiKey: savedProvider?.hasApiKey ?? false,
    };

    const saved = await saveProvider(payload);
    setIsNew(false);
    setSelectedId(saved.id);
    setDraft(draftFromProvider(saved));
    setIdEditedManually(true);
    return saved;
  }

  async function handleSaveProvider(event: React.FormEvent) {
    event.preventDefault();
    setSaving(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const saved = await persistCurrentDraft();
      if (saved) {
        setStatusMessage(`Saved provider '${saved.displayName}'.`);
      }
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  }

  async function handleSaveApiKey() {
    const trimmedKey = apiKeyInput.trim();
    if (!trimmedKey) {
      setErrorMessage("Enter an API key before saving.");
      setStatusMessage(null);
      return;
    }

    setKeyBusy(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      let targetId = selectedId;
      if (isNew || !targetId) {
        const saved = await persistCurrentDraft();
        if (!saved) {
          return;
        }
        targetId = saved.id;
      }
      await setProviderApiKey(targetId, trimmedKey);
      setApiKeyInput("");
      setStatusMessage(`Saved API key for '${targetId}' in OS keyring.`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setKeyBusy(false);
    }
  }

  async function handleDeleteApiKey() {
    if (!selectedId || isNew) return;
    setKeyBusy(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      await deleteProviderApiKey(selectedId);
      setApiKeyInput("");
      setStatusMessage(`Removed API key for '${selectedId}' from OS keyring.`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setKeyBusy(false);
    }
  }

  async function handleTestConnection() {
    if (isNew || !selectedId) return;
    setTesting(true);
    setErrorMessage(null);
    setConnectionResult(null);
    try {
      const result = await testProviderConnection(selectedId);
      setConnectionResult(result);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setTesting(false);
    }
  }

  async function handleDiscoverOllamaModels() {
    setDiscovering(true);
    setDiscoveryError(null);
    setStatusMessage(null);
    try {
      const trimmedUrl = draft.baseUrl.trim();
      if (trimmedUrl) {
        const urlError = validateBaseUrl(trimmedUrl);
        if (urlError) {
          setDiscoveryError(urlError);
          return;
        }
      }
      const models = await discoverOllamaModels(trimmedUrl || undefined);
      setDiscoveredModels(models);
      if (models.length === 0) {
        setDiscoveryError("Connected to Ollama, but no models were reported by /api/tags.");
      }
    } catch (error) {
      setDiscoveredModels([]);
      setDiscoveryError(error instanceof Error ? error.message : String(error));
    } finally {
      setDiscovering(false);
    }
  }

  return (
    <div className="space-y-6 max-w-5xl" data-testid="providers-view">
      <section className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4">
        <div className="flex flex-wrap items-center justify-between gap-2 mb-3">
          <div>
            <h2 className="text-sm font-medium text-zinc-200">Add Provider from Template</h2>
            <p className="text-xs text-zinc-400">
              Configure cloud BYOK keys, local Ollama servers, or custom OpenAI-compatible endpoints.
            </p>
          </div>
        </div>
        <div className="grid gap-2 sm:grid-cols-3 lg:grid-cols-6">
          {PROVIDER_TEMPLATES.map((template) => {
            const configured =
              template.singletonId &&
              providers.some((provider) => provider.id === template.singletonId);
            return (
              <button
                key={template.key}
                type="button"
                onClick={() => applyTemplate(template)}
                title={template.description}
                data-testid={`template-${template.key}`}
                className="flex flex-col items-start rounded-lg border border-zinc-800 bg-zinc-950/70 px-3 py-2 text-left transition-colors hover:border-indigo-500/50 hover:bg-zinc-900"
              >
                <span className="flex w-full items-center justify-between gap-1 text-xs font-medium text-zinc-100">
                  <span>{template.label}</span>
                  <Plus className="h-3.5 w-3.5 text-indigo-400 shrink-0" />
                </span>
                <span className="mt-1 text-[10px] text-zinc-500">
                  {configured ? "Configured" : template.capabilities.join(" + ").toUpperCase()}
                </span>
              </button>
            );
          })}
        </div>
      </section>

      <div className="grid gap-6 lg:grid-cols-[minmax(0,1fr)_minmax(0,1.4fr)]">
        <section className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-4 space-y-3">
          <div className="flex items-center justify-between">
            <h2 className="text-sm font-medium text-zinc-200">Configured Providers</h2>
            <span className="rounded-full bg-zinc-800 px-2 py-0.5 text-[11px] text-zinc-300">
              {providers.length}
            </span>
          </div>

          {providers.length === 0 ? (
            <div className="rounded-lg border border-dashed border-zinc-800 p-6 text-center text-xs text-zinc-500">
              No providers saved yet. Choose a template above to add OpenAI, Anthropic, Gemini,
              Ollama, or a custom endpoint.
            </div>
          ) : (
            <div className="space-y-2" data-testid="configured-providers-list">
              {providers.map((provider) => {
                const active = !isNew && selectedId === provider.id;
                return (
                  <button
                    key={provider.id}
                    type="button"
                    onClick={() => selectExisting(provider)}
                    data-testid={`provider-card-${provider.id}`}
                    className={`w-full rounded-lg border p-3 text-left transition-colors ${
                      active
                        ? "border-indigo-500/70 bg-indigo-500/10"
                        : "border-zinc-800/90 bg-zinc-950/60 hover:border-zinc-700 hover:bg-zinc-900/70"
                    }`}
                  >
                    <div className="flex items-start justify-between gap-2">
                      <div className="min-w-0">
                        <div className="truncate text-sm font-medium text-zinc-100">
                          {provider.displayName}
                        </div>
                        <div className="mt-0.5 text-[11px] text-zinc-500">
                          <code>{provider.id}</code> · {KIND_LABELS[provider.kind]}
                        </div>
                      </div>
                      <span
                        className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-medium ${
                          provider.hasApiKey
                            ? "bg-emerald-500/10 text-emerald-400"
                            : provider.requiresApiKey
                              ? "bg-amber-500/10 text-amber-400"
                              : "bg-zinc-800 text-zinc-400"
                        }`}
                      >
                        {provider.hasApiKey
                          ? "Key saved"
                          : provider.requiresApiKey
                            ? "Key missing"
                            : "No key required"}
                      </span>
                    </div>

                    <div className="mt-2 flex flex-wrap items-center gap-1.5 text-[10px]">
                      {provider.capabilities.map((cap) => (
                        <span
                          key={cap}
                          className="rounded bg-zinc-800 px-1.5 py-0.5 font-medium uppercase text-zinc-300"
                        >
                          {cap}
                        </span>
                      ))}
                      {provider.defaultModel && (
                        <span className="truncate rounded bg-zinc-900 px-1.5 py-0.5 text-zinc-400">
                          {provider.defaultModel}
                        </span>
                      )}
                    </div>
                    {provider.baseUrl && (
                      <div className="mt-1.5 truncate text-[11px] text-zinc-500">
                        {provider.baseUrl}
                      </div>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </section>

        <section className="space-y-4">
          <form
            onSubmit={handleSaveProvider}
            className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 space-y-4"
            data-testid="provider-editor-form"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div>
                <h2 className="text-sm font-medium text-zinc-200">
                  {isNew ? "New Provider" : `Edit ${savedProvider?.displayName ?? draft.id}`}
                </h2>
                <p className="text-xs text-zinc-500">
                  Metadata is written to <code>providers.json</code>; keys never touch JSON.
                </p>
              </div>
              {!isNew && (
                <span className="rounded-full bg-zinc-800 px-2.5 py-0.5 text-[11px] text-zinc-300">
                  {isDirty ? "Unsaved changes" : "Saved"}
                </span>
              )}
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
              <label className="block space-y-1 text-xs">
                <span className="text-zinc-400">Display Name</span>
                <input
                  type="text"
                  value={draft.displayName}
                  onChange={(event) => {
                    const displayName = event.target.value;
                    setDraft((current) => ({
                      ...current,
                      displayName,
                      id:
                        isNew && !idEditedManually
                          ? uniqueProviderId(displayName, providers)
                          : current.id,
                    }));
                  }}
                  placeholder="OpenAI"
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
                />
              </label>

              <label className="block space-y-1 text-xs">
                <span className="text-zinc-400">Provider ID</span>
                <input
                  type="text"
                  value={draft.id}
                  disabled={!isNew}
                  onChange={(event) => {
                    setIdEditedManually(true);
                    setDraft((current) => ({ ...current, id: event.target.value.toLowerCase() }));
                  }}
                  placeholder="openai"
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 font-mono text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none disabled:cursor-not-allowed disabled:text-zinc-500"
                />
              </label>

              <label className="block space-y-1 text-xs">
                <span className="text-zinc-400">Provider Kind</span>
                <select
                  value={draft.kind}
                  onChange={(event) => {
                    const nextKind = event.target.value as ProviderKind;
                    setDraft((current) => ({
                      ...current,
                      kind: nextKind,
                      baseUrl:
                        nextKind === "ollama" && !current.baseUrl.trim()
                          ? "http://localhost:11434"
                          : current.baseUrl,
                      requiresApiKey:
                        nextKind === "ollama" ||
                        nextKind === "localWhisper" ||
                        nextKind === "localParakeet"
                          ? false
                          : nextKind === "openai" ||
                              nextKind === "anthropic" ||
                              nextKind === "gemini"
                            ? true
                            : current.requiresApiKey,
                    }));
                  }}
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 focus:border-indigo-500 focus:outline-none"
                >
                  {(Object.keys(KIND_LABELS) as ProviderKind[]).map((kind) => (
                    <option key={kind} value={kind}>
                      {KIND_LABELS[kind]}
                    </option>
                  ))}
                </select>
              </label>

              <div className="space-y-1 text-xs">
                <span className="text-zinc-400">Capabilities</span>
                <div className="flex items-center gap-4 rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2">
                  <label className="flex items-center gap-2 text-zinc-200">
                    <input
                      type="checkbox"
                      checked={draft.capabilities.includes("stt")}
                      onChange={() => toggleCapability("stt")}
                      className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                    />
                    <span>STT</span>
                  </label>
                  <label className="flex items-center gap-2 text-zinc-200">
                    <input
                      type="checkbox"
                      checked={draft.capabilities.includes("llm")}
                      onChange={() => toggleCapability("llm")}
                      className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                    />
                    <span>LLM</span>
                  </label>
                </div>
              </div>

              <label className="block space-y-1 text-xs sm:col-span-2">
                <span className="text-zinc-400">
                  Base URL {draft.kind === "openaiCompat" ? "(required)" : "(optional)"}
                </span>
                <input
                  type="url"
                  value={draft.baseUrl}
                  onChange={(event) =>
                    setDraft((current) => ({ ...current, baseUrl: event.target.value }))
                  }
                  placeholder={BASE_URL_PLACEHOLDERS[draft.kind]}
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
                />
              </label>

              <label className="block space-y-1 text-xs">
                <span className="text-zinc-400">
                  Default Model {draft.kind === "openaiCompat" ? "(required)" : ""}
                </span>
                <input
                  type="text"
                  value={draft.defaultModel}
                  onChange={(event) =>
                    setDraft((current) => ({ ...current, defaultModel: event.target.value }))
                  }
                  placeholder={
                    draft.kind === "ollama"
                      ? "llama3.2:3b"
                      : draft.capabilities.includes("stt") && !draft.capabilities.includes("llm")
                        ? "whisper-1"
                        : "gpt-4.1-mini"
                  }
                  className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
                />
              </label>

              <div className="flex items-end pb-1">
                <label className="flex items-center gap-2 text-xs text-zinc-300">
                  <input
                    type="checkbox"
                    checked={draft.requiresApiKey}
                    onChange={(event) =>
                      setDraft((current) => ({
                        ...current,
                        requiresApiKey: event.target.checked,
                      }))
                    }
                    className="rounded border-zinc-700 bg-zinc-900 accent-indigo-500"
                  />
                  <span>Requires API key</span>
                </label>
              </div>
            </div>

            {draft.kind === "ollama" && (
              <div className="rounded-lg border border-zinc-800 bg-zinc-950/70 p-3 space-y-2.5">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="flex items-center gap-1.5 text-xs font-medium text-zinc-200">
                    <Server className="h-3.5 w-3.5 text-indigo-400" />
                    <span>Ollama Model Discovery</span>
                  </div>
                  <button
                    type="button"
                    onClick={() => void handleDiscoverOllamaModels()}
                    disabled={discovering}
                    data-testid="discover-ollama-btn"
                    className="inline-flex items-center gap-1.5 rounded-md bg-zinc-800 px-2.5 py-1.5 text-[11px] font-medium text-zinc-200 hover:bg-zinc-700 disabled:opacity-50"
                  >
                    {discovering ? (
                      <LoaderCircle className="h-3.5 w-3.5 animate-spin" />
                    ) : (
                      <RefreshCw className="h-3.5 w-3.5" />
                    )}
                    <span>Discover Models</span>
                  </button>
                </div>

                {discoveredModels.length > 0 && (
                  <div className="flex flex-wrap gap-1.5" data-testid="discovered-ollama-models">
                    {discoveredModels.map((model) => {
                      const active = draft.defaultModel.trim() === model;
                      return (
                        <button
                          key={model}
                          type="button"
                          onClick={() =>
                            setDraft((current) => ({ ...current, defaultModel: model }))
                          }
                          className={`rounded-md px-2 py-1 text-[11px] transition-colors ${
                            active
                              ? "bg-indigo-500 text-white"
                              : "bg-zinc-800 text-zinc-300 hover:bg-zinc-700"
                          }`}
                        >
                          {model}
                        </button>
                      );
                    })}
                  </div>
                )}
                {discoveryError && <p className="text-[11px] text-rose-400">{discoveryError}</p>}
              </div>
            )}

            <div className="flex flex-wrap items-center justify-between gap-2 pt-1">
              <button
                type="submit"
                disabled={saving}
                data-testid="save-provider-btn"
                className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-500 px-3.5 py-2 text-xs font-medium text-white transition-colors hover:bg-indigo-400 disabled:opacity-50"
              >
                {saving && <LoaderCircle className="h-3.5 w-3.5 animate-spin" />}
                <span>{isNew ? "Add Provider" : "Save Provider"}</span>
              </button>
            </div>
          </form>

          <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <KeyRound className="h-4 w-4 text-zinc-400" />
                <h3 className="text-sm font-medium text-zinc-200">API Key (Write-Only Keyring)</h3>
              </div>
              <span
                data-testid="api-key-status"
                className={`rounded-full px-2.5 py-0.5 text-[11px] font-medium ${
                  savedProvider?.hasApiKey
                    ? "bg-emerald-500/10 text-emerald-400"
                    : "bg-zinc-800 text-zinc-400"
                }`}
              >
                {savedProvider?.hasApiKey ? "Stored in OS Keyring" : "Not stored"}
              </span>
            </div>
            <p className="text-xs text-zinc-500">
              API keys are stored directly in the OS credential vault and are never read back to the
              UI.
            </p>
            <div className="flex flex-wrap items-center gap-2">
              <input
                type="password"
                autoComplete="off"
                value={apiKeyInput}
                onChange={(event) => setApiKeyInput(event.target.value)}
                placeholder={
                  savedProvider?.hasApiKey
                    ? "Enter a new key to replace the stored key"
                    : "Paste provider API key"
                }
                data-testid="api-key-input"
                className="min-w-52 flex-1 rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 placeholder:text-zinc-600 focus:border-indigo-500 focus:outline-none"
              />
              <button
                type="button"
                onClick={() => void handleSaveApiKey()}
                disabled={keyBusy || !apiKeyInput.trim()}
                data-testid="save-api-key-btn"
                className="rounded-lg bg-zinc-800 px-3 py-2 text-xs font-medium text-zinc-100 hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-50"
              >
                Save Key
              </button>
              <button
                type="button"
                onClick={() => void handleDeleteApiKey()}
                disabled={keyBusy || isNew || !savedProvider?.hasApiKey}
                data-testid="remove-api-key-btn"
                className="inline-flex items-center gap-1 rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs font-medium text-rose-300 hover:bg-rose-500/10 disabled:cursor-not-allowed disabled:opacity-40"
              >
                <Trash2 className="h-3.5 w-3.5" />
                <span>Remove Key</span>
              </button>
            </div>
          </div>

          <div className="rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5 space-y-3">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <Wifi className="h-4 w-4 text-zinc-400" />
                <div>
                  <h3 className="text-sm font-medium text-zinc-200">Connection Test</h3>
                  <p className="text-xs text-zinc-500">
                    Verifies saved endpoint configuration, keyring secret, and model reachability.
                  </p>
                </div>
              </div>
              <button
                type="button"
                onClick={() => void handleTestConnection()}
                disabled={testing || isNew || isDirty}
                data-testid="test-connection-btn"
                title={
                  isNew || isDirty
                    ? "Save the provider before testing its connection"
                    : "Run live connection diagnostic"
                }
                className="inline-flex items-center gap-1.5 rounded-lg bg-zinc-800 px-3 py-2 text-xs font-medium text-zinc-100 hover:bg-zinc-700 disabled:cursor-not-allowed disabled:opacity-50"
              >
                {testing && <LoaderCircle className="h-3.5 w-3.5 animate-spin" />}
                <span>Test Connection</span>
              </button>
            </div>

            {(isNew || isDirty) && (
              <p className="text-[11px] text-zinc-500">
                Save provider changes before running a connection test.
              </p>
            )}

            {connectionResult && (
              <div
                data-testid="connection-result"
                className={`flex items-start gap-2 rounded-lg border p-3 text-xs ${
                  connectionResult.success
                    ? "border-emerald-500/30 bg-emerald-500/10 text-emerald-300"
                    : "border-rose-500/30 bg-rose-500/10 text-rose-300"
                }`}
              >
                {connectionResult.success ? (
                  <CheckCircle2 className="mt-0.5 h-4 w-4 shrink-0" />
                ) : (
                  <XCircle className="mt-0.5 h-4 w-4 shrink-0" />
                )}
                <div className="min-w-0 space-y-0.5">
                  <div className="font-medium">
                    {connectionResult.success
                      ? `Connected to ${connectionResult.providerId} in ${connectionResult.latencyMs} ms`
                      : `Connection failed (${connectionResult.latencyMs} ms)`}
                  </div>
                  {connectionResult.error && (
                    <div className="break-words text-[11px] opacity-90">
                      {connectionResult.error}
                    </div>
                  )}
                </div>
              </div>
            )}
          </div>

          {statusMessage && (
            <p className="text-xs text-emerald-400" role="status" data-testid="provider-status">
              {statusMessage}
            </p>
          )}
          {errorMessage && (
            <p className="text-xs text-rose-400" role="alert" data-testid="provider-error">
              {errorMessage}
            </p>
          )}
        </section>
      </div>
    </div>
  );
}
