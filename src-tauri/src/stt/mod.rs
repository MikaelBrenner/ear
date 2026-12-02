mod gemini;
mod local_parakeet;
mod local_whisper;
mod openai;

use async_trait::async_trait;

pub use self::gemini::GeminiSttProvider;
pub use self::local_parakeet::LocalParakeetProvider;
pub use self::local_whisper::LocalWhisperProvider;
pub use self::openai::OpenAiSttProvider;
use crate::audio::AudioClip;
use crate::error::{EarError, EarResult};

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
    async fn test_connection(&self, _model_id: &str) -> EarResult<u64> {
        Err(EarError::NotImplemented(
            "connection testing for this STT provider",
        ))
    }
}
