use std::{
    fmt::Write as _,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use futures_util::StreamExt;
use reqwest::{header::RANGE, Client, StatusCode};
use sha2::{Digest, Sha256};

use crate::{
    domain::ModelDownloadProgress,
    error::{EarError, EarResult},
    models::catalog::{artifact_target_path, LocalModelSpec, ModelArtifact},
};

const PROGRESS_THROTTLE: Duration = Duration::from_millis(100);

pub trait ModelDownloadSink: Send + Sync {
    fn emit(&self, progress: ModelDownloadProgress);
}

#[derive(Default)]
pub struct DownloadControl {
    cancelled: AtomicBool,
}

impl DownloadControl {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::Acquire)
    }
}

pub async fn download_model_spec(
    spec: &LocalModelSpec,
    models_root: &Path,
    control: &DownloadControl,
    sink: &dyn ModelDownloadSink,
) -> EarResult<()> {
    let client = Client::builder()
        .user_agent(concat!("Ear/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| EarError::Model(format!("failed to create download client: {error}")))?;

    let expected_total = (spec.total_bytes() > 0).then_some(spec.total_bytes());
    let mut completed_bytes = 0_u64;
    let mut last_emit: Option<Instant> = None;

    for artifact in &spec.artifacts {
        if control.is_cancelled() {
            sink.emit(ModelDownloadProgress {
                model_id: spec.id.clone(),
                downloaded_bytes: completed_bytes,
                total_bytes: expected_total,
                status: "cancelled".to_string(),
                error: None,
            });
            return Err(EarError::Model("model download cancelled".to_string()));
        }

        let target = artifact_target_path(models_root, spec, artifact)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(model_io_error)?;
        }

        if let Ok(meta) = fs::metadata(&target) {
            if meta.is_file() && meta.len() > 0 && verify_file_sha256(&target, &artifact.sha256)? {
                completed_bytes = completed_bytes.saturating_add(meta.len());
                continue;
            }
            let _ = fs::remove_file(&target);
        }

        let part = part_path_for(&target);
        match download_artifact(
            &client,
            spec,
            artifact,
            &part,
            &target,
            completed_bytes,
            expected_total,
            control,
            sink,
            &mut last_emit,
        )
        .await
        {
            Ok(artifact_bytes) => {
                completed_bytes = completed_bytes.saturating_add(artifact_bytes);
            }
            Err(error) => {
                if control.is_cancelled() {
                    let partial_len = fs::metadata(&part).map(|meta| meta.len()).unwrap_or(0);
                    sink.emit(ModelDownloadProgress {
                        model_id: spec.id.clone(),
                        downloaded_bytes: completed_bytes.saturating_add(partial_len),
                        total_bytes: expected_total,
                        status: "cancelled".to_string(),
                        error: None,
                    });
                } else {
                    sink.emit(ModelDownloadProgress {
                        model_id: spec.id.clone(),
                        downloaded_bytes: completed_bytes,
                        total_bytes: expected_total,
                        status: "failed".to_string(),
                        error: Some(error.to_string()),
                    });
                }
                return Err(error);
            }
        }
    }

    sink.emit(ModelDownloadProgress {
        model_id: spec.id.clone(),
        downloaded_bytes: completed_bytes,
        total_bytes: expected_total.or(Some(completed_bytes)),
        status: "completed".to_string(),
        error: None,
    });
    Ok(())
}

pub fn delete_model_artifacts(spec: &LocalModelSpec, models_root: &Path) -> EarResult<()> {
    match spec.engine {
        crate::domain::LocalModelEngine::Whisper => {
            for artifact in &spec.artifacts {
                let target = artifact_target_path(models_root, spec, artifact)?;
                let part = part_path_for(&target);
                remove_file_if_exists(&target)?;
                remove_file_if_exists(&part)?;
            }
        }
        crate::domain::LocalModelEngine::Parakeet => {
            let dir = models_root.join("parakeet").join(&spec.id);
            match fs::remove_dir_all(&dir) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(model_io_error(error)),
            }
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn download_artifact(
    client: &Client,
    spec: &LocalModelSpec,
    artifact: &ModelArtifact,
    part_path: &Path,
    target_path: &Path,
    completed_bytes: u64,
    expected_total: Option<u64>,
    control: &DownloadControl,
    sink: &dyn ModelDownloadSink,
    last_emit: &mut Option<Instant>,
) -> EarResult<u64> {
    let mut existing_part_bytes = fs::metadata(part_path).map(|meta| meta.len()).unwrap_or(0);
    if artifact.size_bytes > 0 && existing_part_bytes > artifact.size_bytes {
        remove_file_if_exists(part_path)?;
        existing_part_bytes = 0;
    }

    if artifact.size_bytes > 0 && existing_part_bytes == artifact.size_bytes {
        sink.emit(ModelDownloadProgress {
            model_id: spec.id.clone(),
            downloaded_bytes: completed_bytes.saturating_add(existing_part_bytes),
            total_bytes: expected_total,
            status: "verifying".to_string(),
            error: None,
        });
        if verify_file_sha256(part_path, &artifact.sha256)? {
            rename_replacing(part_path, target_path)?;
            return Ok(existing_part_bytes);
        }
        remove_file_if_exists(part_path)?;
        existing_part_bytes = 0;
    }

    let mut request = client.get(&artifact.url);
    if existing_part_bytes > 0 {
        request = request.header(RANGE, format!("bytes={existing_part_bytes}-"));
    }

    let mut response = request
        .send()
        .await
        .map_err(|error| EarError::Model(format!("model download failed: {error}")))?;

    if response.status() == StatusCode::RANGE_NOT_SATISFIABLE && existing_part_bytes > 0 {
        remove_file_if_exists(part_path)?;
        existing_part_bytes = 0;
        response = client
            .get(&artifact.url)
            .send()
            .await
            .map_err(|error| EarError::Model(format!("model download failed: {error}")))?;
    }

    let status = response.status();
    if !status.is_success() {
        return Err(EarError::Model(format!(
            "model server returned HTTP {}",
            status.as_u16()
        )));
    }

    let (mut file, mut artifact_downloaded) =
        if existing_part_bytes > 0 && status == StatusCode::PARTIAL_CONTENT {
            let file = OpenOptions::new()
                .create(true)
                .append(true)
                .open(part_path)
                .map_err(model_io_error)?;
            (file, existing_part_bytes)
        } else {
            let file = OpenOptions::new()
                .create(true)
                .write(true)
                .truncate(true)
                .open(part_path)
                .map_err(model_io_error)?;
            (file, 0_u64)
        };

    let inferred_total = expected_total.or_else(|| {
        response.content_length().map(|len| {
            completed_bytes
                .saturating_add(artifact_downloaded)
                .saturating_add(len)
        })
    });

    maybe_emit_downloading(
        sink,
        &spec.id,
        completed_bytes.saturating_add(artifact_downloaded),
        inferred_total,
        last_emit,
    );

    let mut stream = response.bytes_stream();
    while let Some(chunk_result) = stream.next().await {
        if control.is_cancelled() {
            let _ = file.flush();
            return Err(EarError::Model("model download cancelled".to_string()));
        }
        let chunk = chunk_result
            .map_err(|error| EarError::Model(format!("model download stream failed: {error}")))?;
        file.write_all(&chunk).map_err(model_io_error)?;
        artifact_downloaded = artifact_downloaded.saturating_add(chunk.len() as u64);
        if control.is_cancelled() {
            let _ = file.flush();
            return Err(EarError::Model("model download cancelled".to_string()));
        }
        maybe_emit_downloading(
            sink,
            &spec.id,
            completed_bytes.saturating_add(artifact_downloaded),
            inferred_total,
            last_emit,
        );
    }

    file.flush().map_err(model_io_error)?;
    file.sync_all().map_err(model_io_error)?;
    drop(file);

    sink.emit(ModelDownloadProgress {
        model_id: spec.id.clone(),
        downloaded_bytes: completed_bytes.saturating_add(artifact_downloaded),
        total_bytes: inferred_total,
        status: "verifying".to_string(),
        error: None,
    });

    if !verify_file_sha256(part_path, &artifact.sha256)? {
        remove_file_if_exists(part_path)?;
        return Err(EarError::Model(format!(
            "SHA-256 verification failed for '{}'",
            artifact.relative_path
        )));
    }

    rename_replacing(part_path, target_path)?;
    Ok(artifact_downloaded)
}

fn maybe_emit_downloading(
    sink: &dyn ModelDownloadSink,
    model_id: &str,
    downloaded_bytes: u64,
    total_bytes: Option<u64>,
    last_emit: &mut Option<Instant>,
) {
    let now = Instant::now();
    let should_emit = last_emit
        .map(|previous| now.saturating_duration_since(previous) >= PROGRESS_THROTTLE)
        .unwrap_or(true);
    if should_emit {
        *last_emit = Some(now);
        sink.emit(ModelDownloadProgress {
            model_id: model_id.to_string(),
            downloaded_bytes,
            total_bytes,
            status: "downloading".to_string(),
            error: None,
        });
    }
}

pub fn verify_file_sha256(path: &Path, expected_hex: &str) -> EarResult<bool> {
    if expected_hex.trim().is_empty() {
        return Ok(true);
    }
    let mut file = File::open(path).map_err(model_io_error)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(model_io_error)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut actual = String::with_capacity(digest.len() * 2);
    for byte in digest {
        let _ = write!(&mut actual, "{byte:02x}");
    }
    Ok(actual == expected_hex.trim().to_ascii_lowercase())
}

fn part_path_for(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "artifact".to_string());
    target.with_file_name(format!("{name}.part"))
}

fn rename_replacing(from: &Path, to: &Path) -> EarResult<()> {
    remove_file_if_exists(to)?;
    fs::rename(from, to).map_err(model_io_error)
}

fn remove_file_if_exists(path: &Path) -> EarResult<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(model_io_error(error)),
    }
}

fn model_io_error(error: std::io::Error) -> EarError {
    EarError::Model(error.to_string())
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::{
        domain::LocalModelEngine,
        test_support::{MockHttpServer, MockResponse},
    };

    #[derive(Default)]
    struct RecordingSink {
        events: Mutex<Vec<ModelDownloadProgress>>,
        cancel_after_first: Option<Arc<DownloadControl>>,
    }

    impl ModelDownloadSink for RecordingSink {
        fn emit(&self, progress: ModelDownloadProgress) {
            if progress.status == "downloading" {
                if let Some(control) = &self.cancel_after_first {
                    control.cancel();
                }
            }
            self.events.lock().expect("events").push(progress);
        }
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(bytes);
        let digest = hasher.finalize();
        let mut out = String::with_capacity(64);
        for byte in digest {
            let _ = write!(&mut out, "{byte:02x}");
        }
        out
    }

    fn whisper_test_spec(url: String, bytes: &[u8], sha256: String) -> LocalModelSpec {
        LocalModelSpec {
            id: "whisper-tiny".to_string(),
            display_name: "Whisper Tiny".to_string(),
            engine: LocalModelEngine::Whisper,
            quantization: "F16".to_string(),
            disk_size_mb: 1,
            estimated_ram_mb: 10,
            languages: "en".to_string(),
            artifacts: vec![ModelArtifact {
                relative_path: "ggml-tiny.bin".to_string(),
                url,
                size_bytes: bytes.len() as u64,
                sha256,
            }],
        }
    }

    #[tokio::test]
    async fn resumes_from_partial_file_using_http_range_and_verifies_sha256() {
        let full = b"hello-resumed-whisper-weights-payload".to_vec();
        let split = 14_usize;
        let server = MockHttpServer::start(vec![MockResponse::bytes(206, full[split..].to_vec())
            .with_header(
                "Content-Range",
                format!("bytes {split}-{}/{}", full.len() - 1, full.len()),
            )]);
        let dir = tempfile::tempdir().expect("tempdir");
        let spec = whisper_test_spec(
            format!("{}/ggml-tiny.bin", server.url()),
            &full,
            sha256_hex(&full),
        );
        let target = artifact_target_path(dir.path(), &spec, &spec.artifacts[0]).expect("target");
        fs::create_dir_all(target.parent().expect("parent")).expect("mkdir");
        fs::write(part_path_for(&target), &full[..split]).expect("seed partial");

        let sink = RecordingSink::default();
        let control = DownloadControl::default();
        download_model_spec(&spec, dir.path(), &control, &sink)
            .await
            .expect("resumed download");

        assert_eq!(fs::read(&target).expect("final weights"), full);
        assert!(!part_path_for(&target).exists());
        let requests = server.requests();
        assert_eq!(requests[0].header("range"), Some("bytes=14-"));
        let statuses = sink
            .events
            .lock()
            .expect("events")
            .iter()
            .map(|event| event.status.clone())
            .collect::<Vec<_>>();
        assert!(statuses.contains(&"verifying".to_string()));
        assert_eq!(statuses.last().map(String::as_str), Some("completed"));
    }

    #[tokio::test]
    async fn restarts_cleanly_when_server_ignores_range_with_200() {
        let full = b"fresh-200-body-ignoring-range".to_vec();
        let server = MockHttpServer::start(vec![MockResponse::bytes(200, full.clone())]);
        let dir = tempfile::tempdir().expect("tempdir");
        let spec = whisper_test_spec(
            format!("{}/ggml-tiny.bin", server.url()),
            &full,
            sha256_hex(&full),
        );
        let target = artifact_target_path(dir.path(), &spec, &spec.artifacts[0]).expect("target");
        fs::create_dir_all(target.parent().expect("parent")).expect("mkdir");
        fs::write(part_path_for(&target), b"stale-partial-prefix").expect("seed partial");

        let sink = RecordingSink::default();
        download_model_spec(&spec, dir.path(), &DownloadControl::default(), &sink)
            .await
            .expect("full restart");

        assert_eq!(fs::read(&target).expect("final"), full);
    }

    #[tokio::test]
    async fn sha256_mismatch_deletes_corrupt_partial_and_reports_failure() {
        let payload = b"corrupted-model-bytes".to_vec();
        let server = MockHttpServer::start(vec![MockResponse::bytes(200, payload.clone())]);
        let dir = tempfile::tempdir().expect("tempdir");
        let spec = whisper_test_spec(
            format!("{}/ggml-tiny.bin", server.url()),
            &payload,
            "0".repeat(64),
        );
        let target = artifact_target_path(dir.path(), &spec, &spec.artifacts[0]).expect("target");

        let sink = RecordingSink::default();
        let err = download_model_spec(&spec, dir.path(), &DownloadControl::default(), &sink)
            .await
            .expect_err("sha mismatch");
        assert!(err.to_string().contains("SHA-256"));
        assert!(!target.exists());
        assert!(!part_path_for(&target).exists());
        let events = sink.events.lock().expect("events");
        assert_eq!(
            events.last().map(|event| event.status.as_str()),
            Some("failed")
        );
    }

    #[tokio::test]
    async fn cancel_preserves_partial_file_and_throttles_progress_events() {
        let payload = vec![b'a'; 64 * 1024];
        let server = MockHttpServer::start(vec![MockResponse::bytes(200, payload.clone())
            .with_chunk_delay(4096, Duration::from_millis(15))]);
        let dir = tempfile::tempdir().expect("tempdir");
        let spec = whisper_test_spec(
            format!("{}/ggml-tiny.bin", server.url()),
            &payload,
            sha256_hex(&payload),
        );
        let control = Arc::new(DownloadControl::default());
        let sink = RecordingSink {
            events: Mutex::new(Vec::new()),
            cancel_after_first: Some(Arc::clone(&control)),
        };

        let err = download_model_spec(&spec, dir.path(), &control, &sink)
            .await
            .expect_err("cancelled");
        assert!(err.to_string().contains("cancelled"));
        let target = artifact_target_path(dir.path(), &spec, &spec.artifacts[0]).expect("target");
        assert!(!target.exists());
        assert!(part_path_for(&target).exists());
        {
            let events = sink.events.lock().expect("events");
            assert_eq!(
                events.last().map(|event| event.status.as_str()),
                Some("cancelled")
            );
        }

        // Verify throttling over a rapid multi-chunk download without cancellation.
        let fast_payload = vec![b'b'; 32 * 1024];
        let fast_server =
            MockHttpServer::start(vec![MockResponse::bytes(200, fast_payload.clone())
                .with_chunk_delay(1024, Duration::from_millis(2))]);
        let fast_spec = whisper_test_spec(
            format!("{}/ggml-tiny.bin", fast_server.url()),
            &fast_payload,
            sha256_hex(&fast_payload),
        );
        let fast_dir = tempfile::tempdir().expect("fast tempdir");
        let fast_sink = RecordingSink::default();
        download_model_spec(
            &fast_spec,
            fast_dir.path(),
            &DownloadControl::default(),
            &fast_sink,
        )
        .await
        .expect("fast download");
        let downloading_count = fast_sink
            .events
            .lock()
            .expect("fast events")
            .iter()
            .filter(|event| event.status == "downloading")
            .count();
        assert!(
            downloading_count <= 4,
            "expected throttled progress, got {downloading_count}"
        );
    }

    #[tokio::test]
    async fn multifile_parakeet_bundle_downloads_and_deletes_cleanly() {
        let enc = b"onnx-encoder-bytes".to_vec();
        let vocab = b"<blk>\na\n".to_vec();
        let server = MockHttpServer::start(vec![
            MockResponse::bytes(200, enc.clone()),
            MockResponse::bytes(200, vocab.clone()),
        ]);
        let dir = tempfile::tempdir().expect("tempdir");
        let spec = LocalModelSpec {
            id: "parakeet-tdt-0.6b-v2-int8".to_string(),
            display_name: "Parakeet v2".to_string(),
            engine: LocalModelEngine::Parakeet,
            quantization: "Int8 ONNX".to_string(),
            disk_size_mb: 1,
            estimated_ram_mb: 10,
            languages: "English".to_string(),
            artifacts: vec![
                ModelArtifact {
                    relative_path: "encoder-model.int8.onnx".to_string(),
                    url: format!("{}/encoder-model.int8.onnx", server.url()),
                    size_bytes: enc.len() as u64,
                    sha256: sha256_hex(&enc),
                },
                ModelArtifact {
                    relative_path: "vocab.txt".to_string(),
                    url: format!("{}/vocab.txt", server.url()),
                    size_bytes: vocab.len() as u64,
                    sha256: sha256_hex(&vocab),
                },
            ],
        };
        let sink = RecordingSink::default();
        download_model_spec(&spec, dir.path(), &DownloadControl::default(), &sink)
            .await
            .expect("parakeet download");
        assert!(crate::models::catalog::is_spec_downloaded(
            dir.path(),
            &spec
        ));
        delete_model_artifacts(&spec, dir.path()).expect("delete parakeet");
        assert!(!dir.path().join("parakeet").join(&spec.id).exists());
    }
}
