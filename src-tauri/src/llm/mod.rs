mod anthropic;
mod gemini;
mod ollama;
mod openai;

use std::time::Instant;

use async_trait::async_trait;

pub use self::anthropic::AnthropicLlmProvider;
pub use self::gemini::GeminiLlmProvider;
pub use self::ollama::OllamaLlmProvider;
pub use self::openai::OpenAiLlmProvider;
use crate::error::EarResult;

#[derive(Debug, Clone)]
pub struct LlmRequest {
    pub model_id: String,
    pub system_prompt: String,
    pub user_prompt: String,
    pub max_tokens: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenUsage {
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct LlmResponse {
    pub text: String,
    pub usage: TokenUsage,
    pub latency_ms: u64,
}

/// Stage 2 Language Model post-processing contract.
#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn id(&self) -> &str;
    async fn complete(&self, request: LlmRequest) -> EarResult<LlmResponse>;

    async fn test_connection(&self, model_id: &str) -> EarResult<u64> {
        let started = Instant::now();
        self.complete(LlmRequest {
            model_id: model_id.to_string(),
            system_prompt: "You are a connection test. Reply with OK only.".to_string(),
            user_prompt: "OK".to_string(),
            max_tokens: Some(1),
        })
        .await?;
        Ok(started.elapsed().as_millis() as u64)
    }
}
