use async_trait::async_trait;

use crate::audio::AudioClip;
use crate::error::EarResult;

#[derive(Debug, Clone)]
pub struct SttRequest {
    pub audio: AudioClip,
    pub model_id: String,
    pub language: String,
    pub translate_to_english: bool,
    pub vocabulary_hints: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SttResponse {
    pub text: String,
    pub detected_language: Option<String>,
    pub latency_ms: u64,
}

/// Stage 1 Speech-to-Text provider contract.
/// Implemented in Wave 4 (OpenAI, Gemini, OpenAI-Compat) and Wave 5 (Local Whisper & Parakeet).
#[async_trait]
pub trait SttProvider: Send + Sync {
    fn id(&self) -> &str;
    async fn transcribe(&self, request: SttRequest) -> EarResult<SttResponse>;
}
