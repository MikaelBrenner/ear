use std::{sync::Arc, time::Instant};

use async_trait::async_trait;

use super::{SttProvider, SttRequest, SttResponse};
use crate::{
    domain::LocalModelEngine,
    error::EarResult,
    models::{LocalTranscribeParams, ModelManager},
};

pub struct LocalParakeetProvider {
    models: Arc<ModelManager>,
}

impl LocalParakeetProvider {
    pub fn new(models: Arc<ModelManager>) -> Self {
        Self { models }
    }
}

#[async_trait]
impl SttProvider for LocalParakeetProvider {
    fn id(&self) -> &str {
        "local-parakeet"
    }

    async fn transcribe(&self, request: SttRequest) -> EarResult<SttResponse> {
        let started = Instant::now();
        let text = self
            .models
            .transcribe(
                LocalModelEngine::Parakeet,
                &request.model_id,
                request.audio.samples,
                LocalTranscribeParams {
                    language: None,
                    translate_to_english: false,
                    vocabulary_hints: request.vocabulary_hints,
                },
            )
            .await?;
        Ok(SttResponse {
            text,
            detected_language: None,
            latency_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn test_connection(&self, model_id: &str) -> EarResult<u64> {
        let started = Instant::now();
        self.models
            .check_ready(LocalModelEngine::Parakeet, model_id)?;
        Ok(started.elapsed().as_millis() as u64)
    }
}
