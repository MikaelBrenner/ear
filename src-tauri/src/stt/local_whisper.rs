use std::{sync::Arc, time::Instant};

use async_trait::async_trait;

use super::{SttProvider, SttRequest, SttResponse};
use crate::{
    domain::LocalModelEngine,
    error::EarResult,
    models::{LocalTranscribeParams, ModelManager},
};

pub struct LocalWhisperProvider {
    models: Arc<ModelManager>,
}

impl LocalWhisperProvider {
    pub fn new(models: Arc<ModelManager>) -> Self {
        Self { models }
    }
}

#[async_trait]
impl SttProvider for LocalWhisperProvider {
    fn id(&self) -> &str {
        "local-whisper"
    }

    async fn transcribe(&self, request: SttRequest) -> EarResult<SttResponse> {
        let started = Instant::now();
        let detected_language = (request.language != "auto" && !request.language.trim().is_empty())
            .then(|| request.language.clone());
        let text = self
            .models
            .transcribe(
                LocalModelEngine::Whisper,
                &request.model_id,
                request.audio.samples,
                LocalTranscribeParams {
                    language: detected_language.clone(),
                    translate_to_english: request.translate_to_english,
                    vocabulary_hints: request.vocabulary_hints,
                },
            )
            .await?;
        Ok(SttResponse {
            text,
            detected_language,
            latency_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn test_connection(&self, model_id: &str) -> EarResult<u64> {
        let started = Instant::now();
        self.models
            .check_ready(LocalModelEngine::Whisper, model_id)?;
        Ok(started.elapsed().as_millis() as u64)
    }
}
