use std::{
    fs,
    path::{Path, PathBuf},
};

use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine as _};
use chrono::Utc;
use tauri::{AppHandle, Emitter, State};

use crate::{
    domain::{DictationRecord, HistoryQuery, RetentionConfig, UsageSummary, VoiceModelRef},
    error::{EarError, EarResult},
    pipeline::dictation::{validated_audio_file, DictationExecutor},
    storage::{ConfigStore, HistoryStore},
    AppState,
};

#[tauri::command]
pub fn query_history(
    query: HistoryQuery,
    state: State<'_, AppState>,
) -> Result<Vec<DictationRecord>, String> {
    state.history.search(&query).map_err(ipc_error)
}

#[tauri::command]
pub fn get_dictation(
    record_id: String,
    state: State<'_, AppState>,
) -> Result<Option<DictationRecord>, String> {
    state.history.get_by_id(&record_id).map_err(ipc_error)
}

#[tauri::command]
pub async fn reprocess_dictation(
    record_id: String,
    override_voice_model: Option<VoiceModelRef>,
    override_mode_id: Option<String>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<DictationRecord, String> {
    let executor = DictationExecutor::new(
        state.data_dir.clone(),
        state.history.clone(),
        state.config.clone(),
        state.secrets.clone(),
        state.paste.clone(),
    )
    .with_models(state.models.clone());

    let updated = executor
        .reprocess(
            &record_id,
            override_voice_model,
            override_mode_id.as_deref(),
        )
        .await
        .map_err(ipc_error)?;

    if let Ok(mut last) = state.last_transcript.lock() {
        if last.as_ref().is_some_and(|item| item.id == updated.id) {
            *last = Some(updated.clone());
        }
    }
    let _ = app.emit("ear://dictation-complete", &updated);
    Ok(updated)
}

#[tauri::command]
pub fn delete_dictation(record_id: String, state: State<'_, AppState>) -> Result<bool, String> {
    delete_dictation_with_stores(state.history.as_ref(), &state.data_dir, &record_id)
        .map_err(ipc_error)
}

#[tauri::command]
pub fn clear_history(state: State<'_, AppState>) -> Result<u64, String> {
    let deleted =
        clear_history_with_stores(state.history.as_ref(), &state.data_dir).map_err(ipc_error)?;
    if let Ok(mut last) = state.last_transcript.lock() {
        *last = None;
    }
    Ok(deleted)
}

#[tauri::command]
pub fn purge_audio_files_only(state: State<'_, AppState>) -> Result<u64, String> {
    purge_audio_files_with_stores(state.history.as_ref(), &state.data_dir).map_err(ipc_error)
}

#[tauri::command]
pub fn run_retention_purge(state: State<'_, AppState>) -> Result<u64, String> {
    enforce_retention_for_stores(
        state.config.as_ref(),
        state.history.as_ref(),
        &state.data_dir,
    )
    .map_err(ipc_error)
}

#[tauri::command]
pub fn get_usage_summary(state: State<'_, AppState>) -> Result<UsageSummary, String> {
    state.history.usage_summary().map_err(ipc_error)
}

#[tauri::command]
pub fn read_audio_base64(
    record_id: String,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    read_audio_base64_with_stores(state.history.as_ref(), &state.data_dir, &record_id)
        .map_err(ipc_error)
}

pub(crate) fn enforce_retention_for_stores(
    config: &dyn ConfigStore,
    history: &dyn HistoryStore,
    data_dir: &Path,
) -> EarResult<u64> {
    let settings = config.load_settings()?;
    enforce_retention_policy(history, &settings.retention, data_dir)
}

pub(crate) fn enforce_retention_policy(
    history: &dyn HistoryStore,
    retention: &RetentionConfig,
    data_dir: &Path,
) -> EarResult<u64> {
    let paths = history.purge_retention_audio_paths(retention, Utc::now())?;
    let count = paths.len() as u64;
    for path in paths.into_iter().flatten() {
        let _ = remove_audio_file_if_inside(data_dir, &path);
    }
    Ok(count)
}

fn delete_dictation_with_stores(
    history: &dyn HistoryStore,
    data_dir: &Path,
    record_id: &str,
) -> EarResult<bool> {
    let existing = history.get_by_id(record_id)?;
    let deleted = history.delete(record_id)?;
    if deleted {
        if let Some(audio_path) = existing.and_then(|record| record.audio_path) {
            let _ = remove_audio_file_if_inside(data_dir, &audio_path);
        }
    }
    Ok(deleted)
}

fn clear_history_with_stores(history: &dyn HistoryStore, data_dir: &Path) -> EarResult<u64> {
    let removed_rows = history.clear()?;
    remove_all_wavs_in_audio_dir(data_dir)?;
    Ok(removed_rows)
}

fn purge_audio_files_with_stores(history: &dyn HistoryStore, data_dir: &Path) -> EarResult<u64> {
    let cleared_paths = history.clear_audio_paths()?;
    let mut removed_files = 0_u64;
    for path in cleared_paths {
        if remove_audio_file_if_inside(data_dir, &path)? {
            removed_files += 1;
        }
    }
    removed_files += remove_all_wavs_in_audio_dir(data_dir)?;
    Ok(removed_files)
}

fn read_audio_base64_with_stores(
    history: &dyn HistoryStore,
    data_dir: &Path,
    record_id: &str,
) -> EarResult<Option<String>> {
    let Some(record) = history.get_by_id(record_id)? else {
        return Ok(None);
    };
    let Some(raw_path) = record.audio_path.as_deref() else {
        return Ok(None);
    };
    let safe_path = match validated_audio_file(data_dir, raw_path) {
        Ok(path) => path,
        Err(_) => return Ok(None),
    };
    let bytes = fs::read(&safe_path).map_err(|error| {
        EarError::Audio(format!(
            "failed to read WAV file {}: {error}",
            safe_path.display()
        ))
    })?;
    Ok(Some(BASE64_STANDARD.encode(bytes)))
}

fn remove_audio_file_if_inside(data_dir: &Path, raw_path: &str) -> EarResult<bool> {
    let Ok(safe_path) = validated_audio_file(data_dir, raw_path) else {
        return Ok(false);
    };
    match fs::remove_file(safe_path) {
        Ok(()) => Ok(true),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(EarError::Audio(format!(
            "failed to remove WAV audio file: {error}"
        ))),
    }
}

fn remove_all_wavs_in_audio_dir(data_dir: &Path) -> EarResult<u64> {
    let audio_dir = data_dir.join("audio");
    if !audio_dir.exists() {
        return Ok(0);
    }
    let mut removed = 0_u64;
    for entry in fs::read_dir(&audio_dir).map_err(|error| {
        EarError::Audio(format!(
            "failed to read audio directory {}: {error}",
            audio_dir.display()
        ))
    })? {
        let entry = entry
            .map_err(|error| EarError::Audio(format!("failed to inspect audio entry: {error}")))?;
        let path: PathBuf = entry.path();
        if path.is_file()
            && path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
        {
            fs::remove_file(&path).map_err(|error| {
                EarError::Audio(format!(
                    "failed to delete audio file {}: {error}",
                    path.display()
                ))
            })?;
            removed += 1;
        }
    }
    Ok(removed)
}

fn ipc_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::AudioClip,
        domain::{DictationMetrics, DictationStatus},
        storage::SqliteHistoryStore,
    };

    fn sample_record(id: &str, audio_path: Option<String>) -> DictationRecord {
        DictationRecord {
            id: id.to_string(),
            created_at: "2026-01-01T00:00:00Z".to_string(),
            status: DictationStatus::Completed,
            mode_id: "message".to_string(),
            mode_name: "Message".to_string(),
            stt_provider: "local-whisper".to_string(),
            stt_model: "whisper-tiny".to_string(),
            llm_provider: None,
            llm_model: None,
            active_app_name: None,
            active_app_id: None,
            selected_text: None,
            raw_transcript: Some("hello".to_string()),
            final_text: Some("hello".to_string()),
            error_message: None,
            audio_path,
            metrics: DictationMetrics::default(),
        }
    }

    #[test]
    fn read_audio_base64_enforces_audio_directory_boundary_and_purge_cleans_files() {
        let temp = tempfile::tempdir().expect("tempdir");
        let data_dir = temp.path();
        let history = SqliteHistoryStore::open(data_dir.join("history.sqlite")).expect("history");

        let valid_wav = data_dir.join("audio").join("rec-1.wav");
        AudioClip::new(vec![0.1; 160])
            .write_wav(&valid_wav)
            .expect("write wav");
        let secret_outside = data_dir.join("outside.wav");
        fs::write(&secret_outside, b"not-for-export").expect("write outside");

        history
            .insert(&sample_record(
                "rec-1",
                Some(valid_wav.to_string_lossy().into_owned()),
            ))
            .expect("insert valid");
        history
            .insert(&sample_record(
                "rec-outside",
                Some(secret_outside.to_string_lossy().into_owned()),
            ))
            .expect("insert outside");

        let encoded = read_audio_base64_with_stores(&history, data_dir, "rec-1")
            .expect("read valid")
            .expect("base64 present");
        let decoded = BASE64_STANDARD.decode(encoded).expect("valid base64");
        assert_eq!(&decoded[..4], b"RIFF");

        assert!(
            read_audio_base64_with_stores(&history, data_dir, "rec-outside")
                .expect("read outside")
                .is_none(),
            "outside paths must not be returned"
        );

        let purged = purge_audio_files_with_stores(&history, data_dir).expect("purge audio");
        assert!(purged >= 1);
        assert!(!valid_wav.exists());
        assert!(secret_outside.exists());
        assert!(history
            .get_by_id("rec-1")
            .expect("record still exists")
            .expect("present")
            .audio_path
            .is_none());
    }
}
