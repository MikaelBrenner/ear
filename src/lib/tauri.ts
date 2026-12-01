import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AudioLevelEvent,
  HealthCheckResponse,
  PipelineStateEvent,
} from "@/types/ipc";

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && Boolean(window.__TAURI_INTERNALS__);
}

export async function healthCheck(): Promise<HealthCheckResponse> {
  if (!isTauriRuntime()) {
    return {
      appName: "Ear",
      version: "0.1.0",
      platform: "browser",
      arch: "web",
      enabledFeatures: ["mock-ipc"],
      runtime: "browser-mock",
    };
  }
  return invoke<HealthCheckResponse>("health_check");
}

export async function toggleHudPreview(): Promise<boolean> {
  if (!isTauriRuntime()) {
    return false;
  }
  return invoke<boolean>("toggle_hud_preview");
}

export async function getPipelineState(): Promise<PipelineStateEvent> {
  if (!isTauriRuntime()) {
    return {
      state: "idle",
      modeId: "message",
      modeName: "Message",
      elapsedMs: 0,
      confirmCancel: false,
    };
  }
  return invoke<PipelineStateEvent>("get_pipeline_state");
}

export async function listenPipelineState(
  handler: (event: PipelineStateEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<PipelineStateEvent>("ear://pipeline-state", (e) => handler(e.payload));
}

export async function listenAudioLevel(
  handler: (event: AudioLevelEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<AudioLevelEvent>("ear://audio-level", (e) => handler(e.payload));
}
