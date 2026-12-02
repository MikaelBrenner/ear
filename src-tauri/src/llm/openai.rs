use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::Client;
use serde_json::{json, Value};

use super::{LlmProvider, LlmRequest, LlmResponse, TokenUsage};
use crate::{
    error::{EarError, EarResult},
    http::{endpoint, request_error, status_error, ProviderStage},
};

pub const OPENAI_LLM_BASE_URL: &str = "https://api.openai.com/v1";

pub struct OpenAiLlmProvider {
    id: String,
    client: Client,
    base_url: String,
    api_key: Option<String>,
}

impl OpenAiLlmProvider {
    pub fn openai(api_key: Option<String>) -> Self {
        Self::new("openai", OPENAI_LLM_BASE_URL, api_key)
            .expect("the built-in OpenAI LLM URL is valid")
    }

    pub fn openai_compatible(
        id: impl Into<String>,
        base_url: impl Into<String>,
        api_key: Option<String>,
    ) -> EarResult<Self> {
        let base_url = base_url.into();
        crate::http::validate_base_url(&base_url)?;
        Self::new(id, &base_url, api_key)
    }

    fn new(id: impl Into<String>, base_url: &str, api_key: Option<String>) -> EarResult<Self> {
        let client = Client::builder()
            .user_agent(concat!("Ear/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|error| EarError::Llm(format!("failed to create HTTP client: {error}")))?;
        Ok(Self {
            id: id.into(),
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
        })
    }

    fn authorize(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        if let Some(api_key) = self.api_key.as_ref().filter(|key| !key.is_empty()) {
            builder.bearer_auth(api_key)
        } else {
            builder
        }
    }
}

#[async_trait]
impl LlmProvider for OpenAiLlmProvider {
    fn id(&self) -> &str {
        &self.id
    }

    async fn complete(&self, request: LlmRequest) -> EarResult<LlmResponse> {
        let started = Instant::now();
        let mut payload = json!({
            "model": request.model_id,
            "messages": [
                { "role": "system", "content": request.system_prompt },
                { "role": "user", "content": request.user_prompt }
            ]
        });
        if let Some(max_tokens) = request.max_tokens {
            payload["max_tokens"] = json!(max_tokens);
        }
        let url = endpoint(&self.base_url, "chat/completions")?;
        let response = self
            .authorize(self.client.post(url).json(&payload))
            .send()
            .await
            .map_err(|error| request_error(ProviderStage::Llm, error))?;
        let status = response.status();
        if !status.is_success() {
            return Err(status_error(ProviderStage::Llm, status));
        }
        let payload = response
            .json::<Value>()
            .await
            .map_err(|error| request_error(ProviderStage::Llm, error))?;
        let text = payload
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|choices| choices.first())
            .and_then(|choice| choice.get("message"))
            .and_then(|message| message.get("content"))
            .and_then(Value::as_str)
            .ok_or_else(|| EarError::Llm("response is missing message content".to_string()))?
            .to_string();
        let usage = payload.get("usage").cloned().unwrap_or_default();
        Ok(LlmResponse {
            text,
            usage: TokenUsage {
                input_tokens: usage.get("prompt_tokens").and_then(Value::as_u64),
                output_tokens: usage.get("completion_tokens").and_then(Value::as_u64),
            },
            latency_ms: started.elapsed().as_millis() as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{MockHttpServer, MockResponse};

    fn request() -> LlmRequest {
        LlmRequest {
            model_id: "gpt-4.1-mini".to_string(),
            system_prompt: "System guardrail".to_string(),
            user_prompt: "Spoken text".to_string(),
            max_tokens: Some(1),
        }
    }

    #[tokio::test]
    async fn openai_chat_extracts_text_and_token_usage() {
        let server = MockHttpServer::start(vec![MockResponse::json(
            200,
            r#"{"choices":[{"message":{"content":"clean text"}}],"usage":{"prompt_tokens":12,"completion_tokens":3}}"#,
        )]);
        let provider = OpenAiLlmProvider::openai_compatible(
            "openai",
            format!("{}/v1", server.url()),
            Some("test-key".to_string()),
        )
        .expect("provider");
        let response = provider.complete(request()).await.expect("completion");
        assert_eq!(response.text, "clean text");
        assert_eq!(response.usage.input_tokens, Some(12));
        assert_eq!(response.usage.output_tokens, Some(3));

        let requests = server.requests();
        let request = &requests[0];
        assert_eq!(request.path, "/v1/chat/completions");
        assert_eq!(request.header("authorization"), Some("Bearer test-key"));
        let payload: Value = serde_json::from_slice(&request.body).expect("request JSON");
        assert_eq!(payload["model"], "gpt-4.1-mini");
        assert_eq!(payload["max_tokens"], 1);
        assert_eq!(payload["messages"][0]["content"], "System guardrail");
        assert_eq!(payload["messages"][1]["content"], "Spoken text");
    }

    #[tokio::test]
    async fn openai_errors_are_sanitized() {
        let server = MockHttpServer::start(vec![MockResponse::json(
            429,
            r#"{"error":"sensitive-response-body"}"#,
        )]);
        let provider = OpenAiLlmProvider::openai_compatible(
            "openai",
            format!("{}/v1", server.url()),
            Some("test-key".to_string()),
        )
        .expect("provider");
        let error = provider
            .complete(request())
            .await
            .expect_err("HTTP failure");
        let message = error.to_string();
        assert!(message.contains("429"));
        assert!(!message.contains("sensitive-response-body"));
    }
}
