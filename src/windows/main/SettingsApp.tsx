import { useEffect, useState } from "react";
import { Download, FolderOpen, RotateCcw, Save, Sliders, Upload, Volume2 } from "lucide-react";
import { HotkeyRecorder } from "@/components/HotkeyRecorder";
import {
  exportPortableBackup,
  getDataPaths,
  importPortableBackup,
  listAudioDevices,
  testSoundCue,
  toggleHudPreview,
} from "@/lib/tauri";
import { useAppStore } from "@/stores/appStore";
import type {
  AppSettings,
  AudioDeviceInfo,
  DataPathsInfo,
  HotkeyTriggerMode,
  PortableBackup,
  SoundCuePack,
} from "@/types/ipc";

export function SettingsApp() {
  const {
    health,
    settings,
    modes,
    updateSettings,
    loadStorage,
    setActiveSection,
  } = useAppStore();

  const [draft, setDraft] = useState<AppSettings | null>(settings ? structuredClone(settings) : null);
  const [devices, setDevices] = useState<AudioDeviceInfo[]>([]);
  const [dataPaths, setDataPaths] = useState<DataPathsInfo | null>(null);
  const [backupJson, setBackupJson] = useState("");
  const [showImportBackup, setShowImportBackup] = useState(false);

  const [saving, setSaving] = useState(false);
  const [statusMessage, setStatusMessage] = useState<string | null>(null);
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  useEffect(() => {
    if (settings) {
      setDraft(structuredClone(settings));
    }
  }, [settings]);

  useEffect(() => {
    void listAudioDevices().then(setDevices).catch(() => {});
    void getDataPaths().then(setDataPaths).catch(() => {});
  }, []);

  if (!draft) {
    return (
      <div className="rounded-xl border border-zinc-800 bg-zinc-900/40 p-6 text-xs text-zinc-400">
        Loading settings...
      </div>
    );
  }

  async function handleSaveSettings() {
    if (!draft) return;
    if (
      !Number.isFinite(draft.hotkeys.holdThresholdMs) ||
      draft.hotkeys.holdThresholdMs < 50 ||
      draft.hotkeys.holdThresholdMs > 3000
    ) {
      setErrorMessage("Hold threshold must be between 50ms and 3000ms.");
      return;
    }
    if (
      !Number.isFinite(draft.clipboardRestoreDelayMs) ||
      draft.clipboardRestoreDelayMs < 0 ||
      draft.clipboardRestoreDelayMs > 5000
    ) {
      setErrorMessage("Clipboard restore delay must be between 0ms and 5000ms.");
      return;
    }
    if (!Number.isFinite(draft.modelIdleUnloadMinutes) || draft.modelIdleUnloadMinutes < 0) {
      setErrorMessage("Idle model unload timer must be 0 or greater.");
      return;
    }

    setSaving(true);
    setErrorMessage(null);
    setStatusMessage(null);
    try {
      const normalized: AppSettings = {
        ...draft,
        modelsDir: draft.modelsDir?.trim() ? draft.modelsDir.trim() : null,
        dataDir: draft.dataDir?.trim() ? draft.dataDir.trim() : null,
      };
      await updateSettings(normalized);
      setDataPaths(await getDataPaths());
      setStatusMessage("Settings saved and applied live.");
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    } finally {
      setSaving(false);
    }
  }

  async function handlePreviewCue(cue: "start" | "stop") {
    if (!draft) return;
    try {
      await testSoundCue(draft.soundCuePack, cue, draft.soundCueVolume);
      setErrorMessage(null);
      setStatusMessage(`Played ${cue} cue (${draft.soundCuePack}).`);
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleExportBackup() {
    setErrorMessage(null);
    try {
      const bundle = await exportPortableBackup();
      setBackupJson(JSON.stringify(bundle, null, 2));
      setStatusMessage("Exported portable JSON backup (no secrets included).");
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleImportBackup() {
    setErrorMessage(null);
    if (!backupJson.trim()) {
      setErrorMessage("Paste a portable backup JSON payload before importing.");
      return;
    }
    try {
      const parsed = JSON.parse(backupJson) as PortableBackup;
      await importPortableBackup(parsed);
      await loadStorage();
      setShowImportBackup(false);
      setStatusMessage("Restored portable JSON configuration backup cleanly.");
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  async function handleRerunOnboarding() {
    if (!draft) return;
    try {
      await updateSettings({ ...draft, onboardingCompleted: false });
      setActiveSection("home");
    } catch (error) {
      setErrorMessage(error instanceof Error ? error.message : String(error));
    }
  }

  return (
    <div className="max-w-4xl space-y-6" data-testid="settings-view">
      {errorMessage && (
        <div
          className="rounded-xl border border-rose-500/40 bg-rose-500/10 px-4 py-3 text-xs text-rose-200"
          data-testid="settings-error"
        >
          {errorMessage}
        </div>
      )}
      {statusMessage && (
        <div
          className="rounded-xl border border-emerald-500/40 bg-emerald-500/10 px-4 py-3 text-xs text-emerald-200"
          data-testid="settings-status"
        >
          {statusMessage}
        </div>
      )}

      {/* Global Hotkeys */}
      <section className="space-y-4 rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5">
        <div className="flex items-center gap-2 text-sm font-semibold text-zinc-100">
          <Sliders className="h-4 w-4 text-indigo-400" />
          Global Hotkeys &amp; Trigger Behavior
        </div>
        <div className="grid gap-4 sm:grid-cols-2">
          <HotkeyRecorder
            label="Record / Toggle Dictation"
            description="Supports chords or single modifiers (e.g. RightAlt)"
            value={draft.hotkeys.recordKey}
            onChange={(recordKey) =>
              setDraft({ ...draft, hotkeys: { ...draft.hotkeys, recordKey } })
            }
            testId="settings-record-hotkey"
          />
          <HotkeyRecorder
            label="Cancel Recording"
            description="Press twice if >= 5s"
            value={draft.hotkeys.cancelKey}
            onChange={(cancelKey) =>
              setDraft({ ...draft, hotkeys: { ...draft.hotkeys, cancelKey } })
            }
            testId="settings-cancel-hotkey"
          />
          <HotkeyRecorder
            label="Cycle Active Mode"
            description="Works even while recording"
            value={draft.hotkeys.cycleModeKey}
            onChange={(cycleModeKey) =>
              setDraft({ ...draft, hotkeys: { ...draft.hotkeys, cycleModeKey } })
            }
            testId="settings-cycle-hotkey"
          />
          <HotkeyRecorder
            label="Paste Last Transcription"
            value={draft.hotkeys.pasteLastKey}
            onChange={(pasteLastKey) =>
              setDraft({ ...draft, hotkeys: { ...draft.hotkeys, pasteLastKey } })
            }
            testId="settings-paste-hotkey"
          />
        </div>

        <div className="grid gap-4 sm:grid-cols-2">
          <label className="block text-xs">
            <span className="mb-1 block text-zinc-400">Trigger Mode</span>
            <select
              value={draft.hotkeys.triggerMode}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  hotkeys: {
                    ...draft.hotkeys,
                    triggerMode: e.target.value as HotkeyTriggerMode,
                  },
                })
              }
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
              data-testid="settings-trigger-mode-select"
            >
              <option value="hybrid">Hybrid (Tap to Toggle / Hold to Push-to-Talk)</option>
              <option value="pushToTalk">Push-to-Talk only</option>
              <option value="toggle">Toggle only</option>
            </select>
          </label>
          <label className="block text-xs">
            <span className="mb-1 block text-zinc-400">Hold Threshold (ms)</span>
            <input
              type="number"
              min={50}
              max={3000}
              value={draft.hotkeys.holdThresholdMs}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  hotkeys: {
                    ...draft.hotkeys,
                    holdThresholdMs: Number(e.target.value) || 0,
                  },
                })
              }
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
              data-testid="settings-hold-threshold-input"
            />
          </label>
        </div>
      </section>

      {/* Audio & Cues */}
      <section className="space-y-4 rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5">
        <div className="flex items-center gap-2 text-sm font-semibold text-zinc-100">
          <Volume2 className="h-4 w-4 text-indigo-400" />
          Microphone &amp; Sound Cues
        </div>
        <div className="grid gap-4 sm:grid-cols-3">
          <label className="block text-xs">
            <span className="mb-1 block text-zinc-400">Default Microphone</span>
            <select
              value={draft.selectedMicId ?? ""}
              onChange={(e) =>
                setDraft({ ...draft, selectedMicId: e.target.value || null })
              }
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
              data-testid="settings-mic-select"
            >
              <option value="">Follow System Default</option>
              {devices.map((device) => (
                <option key={device.id} value={device.id}>
                  {device.name}
                  {device.isDefault ? " (Default)" : ""}
                </option>
              ))}
            </select>
          </label>
          <label className="block text-xs">
            <span className="mb-1 block text-zinc-400">Sound Cue Pack</span>
            <select
              value={draft.soundCuePack}
              onChange={(e) =>
                setDraft({ ...draft, soundCuePack: e.target.value as SoundCuePack })
              }
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
              data-testid="settings-cue-pack-select"
            >
              <option value="soft">Soft</option>
              <option value="crisp">Crisp</option>
              <option value="mechanical">Mechanical</option>
              <option value="off">Off</option>
            </select>
          </label>
          <label className="block text-xs">
            <span className="mb-1 block text-zinc-400">
              Cue Volume ({Math.round(draft.soundCueVolume * 100)}%)
            </span>
            <input
              type="range"
              min={0}
              max={1}
              step={0.05}
              value={draft.soundCueVolume}
              onChange={(e) =>
                setDraft({ ...draft, soundCueVolume: Number(e.target.value) })
              }
              className="mt-2 w-full accent-indigo-500"
              data-testid="settings-cue-volume-slider"
            />
          </label>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={() => void handlePreviewCue("start")}
            className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-200 hover:border-zinc-500"
            data-testid="settings-preview-start-cue"
          >
            Preview Start Cue
          </button>
          <button
            type="button"
            onClick={() => void handlePreviewCue("stop")}
            className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-200 hover:border-zinc-500"
            data-testid="settings-preview-stop-cue"
          >
            Preview Stop Cue
          </button>
        </div>
      </section>

      {/* HUD, Paste, Models & System */}
      <section className="space-y-4 rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5">
        <h2 className="text-sm font-semibold text-zinc-100">
          HUD, Output Delivery &amp; System Preferences
        </h2>
        <div className="grid gap-4 sm:grid-cols-3">
          <label className="block text-xs">
            <span className="mb-1 block text-zinc-400">Active Default Mode</span>
            <select
              value={draft.activeModeId}
              onChange={(e) => setDraft({ ...draft, activeModeId: e.target.value })}
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
              data-testid="settings-active-mode-select"
            >
              {modes.map((mode) => (
                <option key={mode.id} value={mode.id}>
                  {mode.name}
                </option>
              ))}
            </select>
          </label>

          <label className="block text-xs">
            <span className="mb-1 block text-zinc-400">Clipboard Restore Delay (ms)</span>
            <input
              type="number"
              min={0}
              max={5000}
              value={draft.clipboardRestoreDelayMs}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  clipboardRestoreDelayMs: Number(e.target.value) || 0,
                })
              }
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
              data-testid="settings-clipboard-delay-input"
            />
          </label>

          <label className="block text-xs">
            <span className="mb-1 block text-zinc-400">Idle Model Unload (minutes, 0 = off)</span>
            <input
              type="number"
              min={0}
              max={240}
              value={draft.modelIdleUnloadMinutes}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  modelIdleUnloadMinutes: Number(e.target.value) || 0,
                })
              }
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 px-3 py-2 text-xs text-zinc-100 outline-none focus:border-indigo-500"
              data-testid="settings-idle-unload-input"
            />
          </label>
        </div>

        <div className="grid gap-3 sm:grid-cols-3">
          <label className="flex items-center gap-2 rounded-lg border border-zinc-800 bg-zinc-950/70 px-3 py-2 text-xs text-zinc-200">
            <input
              type="checkbox"
              checked={draft.hud.miniMode}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  hud: { ...draft.hud, miniMode: e.target.checked },
                })
              }
              className="accent-indigo-500"
              data-testid="settings-hud-mini-checkbox"
            />
            <span>HUD Mini Mode pill</span>
          </label>

          <label className="flex items-center gap-2 rounded-lg border border-zinc-800 bg-zinc-950/70 px-3 py-2 text-xs text-zinc-200">
            <input
              type="checkbox"
              checked={draft.hud.autoCloseAfterPaste}
              onChange={(e) =>
                setDraft({
                  ...draft,
                  hud: { ...draft.hud, autoCloseAfterPaste: e.target.checked },
                })
              }
              className="accent-indigo-500"
              data-testid="settings-hud-autoclose-checkbox"
            />
            <span>Auto-hide HUD after paste</span>
          </label>

          <label className="flex items-center gap-2 rounded-lg border border-zinc-800 bg-zinc-950/70 px-3 py-2 text-xs text-zinc-200">
            <input
              type="checkbox"
              checked={draft.launchAtLogin}
              onChange={(e) =>
                setDraft({ ...draft, launchAtLogin: e.target.checked })
              }
              className="accent-indigo-500"
              data-testid="settings-launch-at-login-checkbox"
            />
            <span>Launch Ear at login</span>
          </label>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={health?.runtime !== "tauri"}
              onClick={() => void toggleHudPreview()}
              className="rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-200 disabled:opacity-40"
              data-testid="settings-toggle-hud-btn"
            >
              Toggle HUD Preview
            </button>
            <button
              type="button"
              onClick={() => void handleRerunOnboarding()}
              className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-200 hover:border-zinc-500"
              data-testid="settings-rerun-onboarding-btn"
            >
              <RotateCcw className="h-3.5 w-3.5" />
              Re-run Onboarding Wizard
            </button>
          </div>
          <button
            type="button"
            disabled={saving}
            onClick={() => void handleSaveSettings()}
            className="inline-flex items-center gap-1.5 rounded-lg bg-indigo-500 px-4 py-2 text-xs font-medium text-white hover:bg-indigo-400 disabled:opacity-50"
            data-testid="save-settings-btn"
          >
            <Save className="h-3.5 w-3.5" />
            {saving ? "Applying..." : "Save & Apply Live"}
          </button>
        </div>
      </section>

      {/* Portable Data Directory & Backup */}
      <section className="space-y-4 rounded-xl border border-zinc-800/80 bg-zinc-900/40 p-5">
        <div className="flex items-center gap-2 text-sm font-semibold text-zinc-100">
          <FolderOpen className="h-4 w-4 text-indigo-400" />
          Data Directory &amp; Portable Configuration Backup
        </div>
        <div className="grid gap-3 text-xs sm:grid-cols-2">
          <div className="rounded-lg border border-zinc-800 bg-zinc-950/60 p-3">
            <div className="text-[11px] text-zinc-500">Active Data Directory</div>
            <div className="mt-0.5 break-all font-mono text-[11px] text-zinc-200" data-testid="settings-data-dir-display">
              {dataPaths?.dataDir ?? "Loading..."}
            </div>
            <div className="mt-2 text-[11px] text-zinc-500">SQLite History &amp; Audio Archive</div>
            <div className="mt-0.5 break-all font-mono text-[11px] text-zinc-400">
              {dataPaths?.databasePath ?? "—"}
            </div>
          </div>

          <label className="block rounded-lg border border-zinc-800 bg-zinc-950/60 p-3">
            <span className="mb-1 block text-[11px] text-zinc-400">
              Custom Local Models Directory (blank uses default models folder)
            </span>
            <input
              type="text"
              value={draft.modelsDir ?? ""}
              onChange={(e) =>
                setDraft({ ...draft, modelsDir: e.target.value || null })
              }
              placeholder={dataPaths?.modelsDir ?? "Default models directory"}
              className="mt-1 w-full rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 font-mono text-xs text-zinc-100 outline-none focus:border-indigo-500"
              data-testid="settings-models-dir-input"
            />
          </label>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={() => void handleExportBackup()}
            className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-200 hover:border-zinc-500"
            data-testid="export-backup-btn"
          >
            <Download className="h-3.5 w-3.5" />
            Export Portable Backup JSON
          </button>
          <button
            type="button"
            onClick={() => setShowImportBackup((open) => !open)}
            className="inline-flex items-center gap-1.5 rounded-lg border border-zinc-700 bg-zinc-950 px-3 py-1.5 text-xs text-zinc-200 hover:border-zinc-500"
            data-testid="toggle-import-backup-btn"
          >
            <Upload className="h-3.5 w-3.5" />
            Import Backup JSON
          </button>
        </div>

        {(backupJson || showImportBackup) && (
          <div className="space-y-2">
            <textarea
              rows={6}
              value={backupJson}
              onChange={(e) => setBackupJson(e.target.value)}
              placeholder="Portable backup JSON (settings, modes, provider endpoints without API keys, vocabulary, replacements)..."
              className="w-full rounded-lg border border-zinc-800 bg-zinc-950 p-3 font-mono text-[11px] text-zinc-200 outline-none focus:border-indigo-500"
              data-testid="portable-backup-textarea"
            />
            {showImportBackup && (
              <button
                type="button"
                onClick={() => void handleImportBackup()}
                className="rounded-lg bg-indigo-500 px-3.5 py-1.5 text-xs font-medium text-white hover:bg-indigo-400"
                data-testid="confirm-import-backup-btn"
              >
                Restore Configuration Backup
              </button>
            )}
          </div>
        )}
      </section>
    </div>
  );
}
