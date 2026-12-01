use async_trait::async_trait;

use crate::error::EarResult;

#[derive(Debug, Clone)]
pub struct LlmRequest {
    pub model_id: String,
    pub system_prompt: String,
    pub user_prompt: String,
}

#[derive(Debug, Clone, Default)]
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
/// Implemented in Wave 4 (OpenAI, Anthropic, Gemini, Ollama, OpenAI-Compat).
#[async_trait]
pub trait LlmProvider: Send + Sync {
    fn id(&self) -> &str;
    async fn complete(&self, request: LlmRequest) -> EarResult<LlmResponse>;
}
