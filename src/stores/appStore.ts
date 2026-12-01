import { create } from "zustand";
import type { HealthCheckResponse, PipelineStateEvent } from "@/types/ipc";

export type NavSection =
  | "home"
  | "modes"
  | "models"
  | "providers"
  | "vocabulary"
  | "history"
  | "settings";

interface AppStoreState {
  activeSection: NavSection;
  health: HealthCheckResponse | null;
  pipeline: PipelineStateEvent;
  hudMiniMode: boolean;
  setActiveSection: (section: NavSection) => void;
  setHealth: (health: HealthCheckResponse) => void;
  setPipeline: (pipeline: PipelineStateEvent) => void;
  toggleHudMiniMode: () => void;
}

export const useAppStore = create<AppStoreState>((set) => ({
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
  setActiveSection: (activeSection) => set({ activeSection }),
  setHealth: (health) => set({ health }),
  setPipeline: (pipeline) => set({ pipeline }),
  toggleHudMiniMode: () => set((s) => ({ hudMiniMode: !s.hudMiniMode })),
}));
