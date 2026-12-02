use std::time::Instant;

use async_trait::async_trait;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::{
    audio::AudioClip,
    domain::{DictationStatus, PipelineState, PipelineStateEvent, SoundCue},
    error::{EarError, EarResult},
    pipeline::dictation::{ActiveDictation, DictationExecutor, DictationStageSink},
    platform::{
        hotkeys::HotkeyAction, overlay::NativeOverlayController, HotkeyActionSink,
        OverlayController,
    },
    AppState,
};

struct TauriStageSink {
    app: AppHandle,
}

#[async_trait]
impl DictationStageSink for TauriStageSink {
    async fn on_stage(&self, stage: PipelineState) {
        let Ok(state) = app_state(&self.app) else {
            return;
        };
        let snapshot = {
            let mut pipeline = state.pipeline.write().await;
            match stage {
                PipelineState::PostProcessing => pipeline.mark_post_processing(),
                PipelineState::Delivering => pipeline.mark_delivering(),
                _ => return,
            }
            pipeline.snapshot()
        };
        emit_pipeline_state(&self.app, &snapshot);
    }
}

#[tauri::command]
pub async fn start_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PipelineStateEvent, String> {
    let _ = state;
    start_recording_impl(&app).await.map_err(ipc_error)
}

pub async fn start_recording_impl(app: &AppHandle) -> EarResult<PipelineStateEvent> {
    let state = app_state(app)?;
    {
        let pipeline_state = state.pipeline.read().await.snapshot().state;
        if !matches!(pipeline_state, PipelineState::Idle | PipelineState::Error) {
            return Err(EarError::InvalidTransition(format!(
                "cannot start recording from {pipeline_state:?}"
            )));
        }
    }
    let settings = state.config.load_settings()?;
    let modes = state.config.list_modes()?;
    let active_app = state.context.active_app()?;
    let mode = crate::pipeline::resolve_mode_for_context(
        &modes,
        &settings.active_mode_id,
        active_app.as_ref(),
    )
    .ok_or_else(|| {
        EarError::Config(format!(
            "active Mode '{}' does not exist",
            settings.active_mode_id
        ))
    })?;
    let selected_text = if mode.context.use_selected_text {
        match state.context.selected_text(120) {
            Ok(text) => text,
            Err(error) => {
                tracing::debug!(%error, "selected-text capture failed; continuing without it");
                None
            }
        }
    } else {
        None
    };
    let dictation = ActiveDictation::new(mode, active_app, selected_text);
    state.audio.start(settings.selected_mic_id.as_deref())?;

    let snapshot = {
        let mut pipeline = state.pipeline.write().await;
        if let Err(error) = pipeline.begin_dictation(dictation, Instant::now()) {
            let _ = state.audio.cancel();
            return Err(error);
        }
        pipeline.snapshot()
    };
    play_cue(app, SoundCue::Start);
    show_overlay(app)?;
    emit_pipeline_state(app, &snapshot);
    Ok(snapshot)
}

#[tauri::command]
pub async fn stop_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PipelineStateEvent, String> {
    let _ = state;
    stop_recording_impl(&app).await.map_err(ipc_error)
}

pub async fn stop_recording_impl(app: &AppHandle) -> EarResult<PipelineStateEvent> {
    let state = app_state(app)?;
    let clip = match state.audio.stop() {
        Ok(clip) => clip,
        Err(error) => {
            report_error(app, error).await?;
            return Err(EarError::Audio(
                "failed to finalize microphone audio".to_string(),
            ));
        }
    };
    play_cue(app, SoundCue::Stop);
    let (dictation, snapshot) = {
        let mut pipeline = state.pipeline.write().await;
        let dictation = pipeline.stop_recording()?;
        let snapshot = pipeline.snapshot();
        (dictation, snapshot)
    };
    let dictation = dictation.ok_or_else(|| {
        EarError::InvalidTransition("active dictation metadata is missing".to_string())
    })?;
    emit_pipeline_state(app, &snapshot);

    let executor = DictationExecutor::new(
        state.data_dir.clone(),
        state.history.clone(),
        state.config.clone(),
        state.secrets.clone(),
        state.paste.clone(),
    )
    .with_models(state.models.clone());
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        process_dictation(app, executor, dictation, clip).await;
    });
    Ok(snapshot)
}

async fn process_dictation(
    app: AppHandle,
    executor: DictationExecutor,
    dictation: ActiveDictation,
    clip: AudioClip,
) {
    let stage_sink = TauriStageSink { app: app.clone() };
    let record = executor
        .execute_with_stage_sink(dictation, clip, &stage_sink)
        .await;
    let state = match app_state(&app) {
        Ok(state) => state,
        Err(error) => {
            tracing::error!(%error, "dictation completed after AppState was dropped");
            return;
        }
    };
    let completed = record.status == DictationStatus::Completed;
    if record.final_text.is_some() {
        if let Ok(mut last) = state.last_transcript.lock() {
            *last = Some(record.clone());
        }
    }
    let snapshot = {
        let mut pipeline = state.pipeline.write().await;
        if completed {
            pipeline.mark_idle();
        } else {
            pipeline.mark_error(
                record
                    .error_message
                    .clone()
                    .unwrap_or_else(|| "dictation failed".to_string()),
            );
        }
        pipeline.snapshot()
    };
    emit_pipeline_state(&app, &snapshot);
    if let Err(error) = app.emit("ear://dictation-complete", &record) {
        tracing::debug!(%error, "failed to emit completed dictation");
    }
    if let Err(error) = crate::commands::history::enforce_retention_for_stores(
        state.config.as_ref(),
        state.history.as_ref(),
        &state.data_dir,
    ) {
        tracing::warn!(%error, "failed to enforce dictation retention policy");
    }
    if completed {
        if let Ok(settings) = state.config.load_settings() {
            if settings.hud.auto_close_after_paste {
                hide_overlay(&app);
            }
        }
    }
}

#[tauri::command]
pub async fn cancel_recording(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<PipelineStateEvent, String> {
    let _ = state;
    cancel_recording_impl(&app).await.map_err(ipc_error)
}

pub async fn cancel_recording_impl(app: &AppHandle) -> EarResult<PipelineStateEvent> {
    let state = app_state(app)?;
    let snapshot = {
        let mut pipeline = state.pipeline.write().await;
        let decision = pipeline.cancel_recording(Instant::now());
        if matches!(decision, crate::pipeline::CancelDecision::Cancelled) {
            if let Err(error) = state.audio.cancel() {
                pipeline.mark_error(error.to_string());
                let error_snapshot = pipeline.snapshot();
                emit_pipeline_state(app, &error_snapshot);
                return Err(error);
            }
            hide_overlay(app);
        }
        pipeline.snapshot()
    };
    emit_pipeline_state(app, &snapshot);
    Ok(snapshot)
}

pub async fn set_active_mode_impl(app: &AppHandle, mode_id: &str) -> EarResult<PipelineStateEvent> {
    let state = app_state(app)?;
    let mode = state
        .config
        .list_modes()?
        .into_iter()
        .find(|mode| mode.id == mode_id)
        .ok_or_else(|| EarError::Config(format!("Mode '{mode_id}' does not exist")))?;
    let mut settings = state.config.load_settings()?;
    settings.active_mode_id = mode.id.clone();
    state.config.save_settings(&settings)?;
    let snapshot = {
        let mut pipeline = state.pipeline.write().await;
        pipeline.set_active_mode_definition(&mode);
        pipeline.snapshot()
    };
    emit_pipeline_state(app, &snapshot);
    Ok(snapshot)
}

async fn cycle_active_mode_impl(app: &AppHandle) -> EarResult<PipelineStateEvent> {
    let state = app_state(app)?;
    let modes = state.config.list_modes()?;
    if modes.is_empty() {
        return Err(EarError::Config("no Modes are configured".to_string()));
    }
    let current = state.pipeline.read().await.snapshot().mode_id;
    let index = modes.iter().position(|mode| mode.id == current);
    let next = modes[(index.unwrap_or(usize::MAX).wrapping_add(1)) % modes.len()].clone();
    set_active_mode_impl(app, &next.id).await
}

#[tauri::command]
pub async fn paste_last_transcription(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let _ = state;
    paste_last_transcription_impl(&app).await.map_err(ipc_error)
}

pub async fn paste_last_transcription_impl(app: &AppHandle) -> EarResult<()> {
    let state = app_state(app)?;
    let text = state
        .last_transcript
        .lock()
        .map_err(|_| EarError::Platform("last transcript lock is poisoned".to_string()))?
        .as_ref()
        .and_then(|record| record.final_text.clone())
        .ok_or_else(|| EarError::Config("no completed transcription is available".to_string()))?;
    let settings = state.config.load_settings()?;
    state
        .paste
        .paste_text(&text, settings.clipboard_restore_delay_ms)
}

pub struct TauriHotkeyActionSink {
    app: AppHandle,
}

impl TauriHotkeyActionSink {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl HotkeyActionSink for TauriHotkeyActionSink {
    fn dispatch(&self, action: HotkeyAction) {
        let app = self.app.clone();
        tauri::async_runtime::spawn(async move {
            let result = match action {
                HotkeyAction::StartRecording => start_recording_impl(&app).await.map(|_| ()),
                HotkeyAction::StopRecording => stop_recording_impl(&app).await.map(|_| ()),
                HotkeyAction::CancelRecording => cancel_recording_impl(&app).await.map(|_| ()),
                HotkeyAction::CycleMode => cycle_active_mode_impl(&app).await.map(|_| ()),
                HotkeyAction::PasteLast => paste_last_transcription_impl(&app).await,
            };
            if let Err(error) = result {
                tracing::warn!(%error, "global hotkey action failed");
                let _ = report_error(&app, error).await;
            }
        });
    }
}

async fn report_error(app: &AppHandle, error: EarError) -> EarResult<()> {
    let state = app_state(app)?;
    let snapshot = {
        let mut pipeline = state.pipeline.write().await;
        pipeline.mark_error(error.to_string());
        pipeline.snapshot()
    };
    emit_pipeline_state(app, &snapshot);
    Ok(())
}

fn app_state(app: &AppHandle) -> EarResult<State<'_, AppState>> {
    app.try_state::<AppState>()
        .ok_or_else(|| EarError::Platform("application state is unavailable".to_string()))
}

fn play_cue(app: &AppHandle, cue: SoundCue) {
    let Ok(state) = app_state(app) else {
        return;
    };
    let Ok(settings) = state.config.load_settings() else {
        return;
    };
    if let Err(error) =
        state
            .sound_cues
            .play(settings.sound_cue_pack, cue, settings.sound_cue_volume)
    {
        tracing::debug!(%error, "failed to play recording sound cue");
    }
}

fn show_overlay(app: &AppHandle) -> EarResult<()> {
    if let Some(overlay) = app.try_state::<NativeOverlayController>() {
        overlay.show()?;
    }
    Ok(())
}

fn hide_overlay(app: &AppHandle) {
    if let Some(overlay) = app.try_state::<NativeOverlayController>() {
        if let Err(error) = overlay.hide() {
            tracing::debug!(%error, "failed to hide recording HUD");
        }
    }
}

pub(crate) fn emit_pipeline_state(app: &AppHandle, payload: &PipelineStateEvent) {
    if let Err(error) = app.emit("ear://pipeline-state", payload) {
        tracing::debug!(%error, "failed to emit pipeline state");
    }
}

fn ipc_error(error: impl Into<EarError>) -> String {
    error.into().to_string()
}
