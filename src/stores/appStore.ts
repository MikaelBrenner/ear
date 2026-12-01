import { create } from "zustand";
import * as ipc from "@/lib/tauri";
import type {
  AppSettings,
  HealthCheckResponse,
  Mode,
  PipelineStateEvent,
  ProviderConfig,
  ReplacementRule,
  VocabularyEntry,
} from "@/types/ipc";

export type NavSection =
  | "home"
  | "modes"
  | "models"
  | "providers"
  | "vocabulary"
  | "history"
  | "settings";

export type StorageStatus = "idle" | "loading" | "ready" | "error";

interface AppStoreState {
  activeSection: NavSection;
  health: HealthCheckResponse | null;
  pipeline: PipelineStateEvent;
  hudMiniMode: boolean;
  settings: AppSettings | null;
  modes: Mode[];
  providers: ProviderConfig[];
  vocabulary: VocabularyEntry[];
  replacements: ReplacementRule[];
  storageStatus: StorageStatus;
  storageError: string | null;
  setActiveSection: (section: NavSection) => void;
  setHealth: (health: HealthCheckResponse) => void;
  setPipeline: (pipeline: PipelineStateEvent) => void;
  toggleHudMiniMode: () => Promise<void>;
  setActiveMode: (modeId: string) => Promise<void>;
  stopRecording: () => Promise<void>;
  cancelRecording: () => Promise<void>;
  loadStorage: () => Promise<void>;
  updateSettings: (settings: AppSettings) => Promise<AppSettings>;
  saveMode: (mode: Mode) => Promise<Mode>;
  deleteMode: (modeId: string) => Promise<void>;
  saveProvider: (provider: ProviderConfig) => Promise<ProviderConfig>;
  setProviderApiKey: (providerId: string, apiKey: string) => Promise<void>;
  deleteProviderApiKey: (providerId: string) => Promise<void>;
  saveVocabulary: (entries: VocabularyEntry[]) => Promise<void>;
  saveReplacements: (rules: ReplacementRule[]) => Promise<void>;
}

export const useAppStore = create<AppStoreState>((set, get) => ({
  activeSection: "home",
  health: null,
  pipeline: {
    state: "idle",
    modeId: "message",
    modeName: "Message",
    elapsedMs: 0,
    confirmCancel: false,
  },
  hudMiniMode: false,
  settings: null,
  modes: [],
  providers: [],
  vocabulary: [],
  replacements: [],
  storageStatus: "idle",
  storageError: null,
  setActiveSection: (activeSection) => set({ activeSection }),
  setHealth: (health) => set({ health }),
  setPipeline: (pipeline) => set({ pipeline }),
  toggleHudMiniMode: async () => {
    const settings = await ipc.setHudMiniMode(!get().hudMiniMode);
    set({ settings, hudMiniMode: settings.hud.miniMode });
  },
  setActiveMode: async (modeId) => {
    const pipeline = await ipc.setActiveMode(modeId);
    const settings = get().settings;
    set({
      pipeline,
      settings: settings ? { ...settings, activeModeId: modeId } : settings,
    });
  },
  stopRecording: async () => set({ pipeline: await ipc.stopRecording() }),
  cancelRecording: async () => set({ pipeline: await ipc.cancelRecording() }),
  loadStorage: async () => {
    set({ storageStatus: "loading", storageError: null });
    try {
      const snapshot = await ipc.loadStorageSnapshot();
      set({
        ...snapshot,
        hudMiniMode: snapshot.settings.hud.miniMode,
        storageStatus: "ready",
        storageError: null,
      });
    } catch (error) {
      set({
        storageStatus: "error",
        storageError: error instanceof Error ? error.message : String(error),
      });
    }
  },
  updateSettings: async (settings) => {
    const updated = await ipc.updateSettings(settings);
    set({ settings: updated, hudMiniMode: updated.hud.miniMode });
    return updated;
  },
  saveMode: async (mode) => {
    const saved = await ipc.saveMode(mode);
    set({ modes: await ipc.listModes() });
    return saved;
  },
  deleteMode: async (modeId) => {
    await ipc.deleteMode(modeId);
    set({ modes: await ipc.listModes() });
  },
  saveProvider: async (provider) => {
    const saved = await ipc.saveProvider(provider);
    set({ providers: await ipc.listProviders() });
    return saved;
  },
  setProviderApiKey: async (providerId, apiKey) => {
    await ipc.setProviderApiKey(providerId, apiKey);
    set({ providers: await ipc.listProviders() });
  },
  deleteProviderApiKey: async (providerId) => {
    await ipc.deleteProviderApiKey(providerId);
    set({ providers: await ipc.listProviders() });
  },
  saveVocabulary: async (entries) => {
    await ipc.saveVocabulary(entries);
    set({ vocabulary: entries });
  },
  saveReplacements: async (rules) => {
    await ipc.saveReplacements(rules);
    set({ replacements: rules });
  },
}));
