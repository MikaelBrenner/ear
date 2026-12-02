use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::Client;
use serde_json::{json, Value};

use super::{LlmProvider, LlmRequest, LlmResponse, TokenUsage};
use crate::{
    error::{EarError, EarResult},
    http::{endpoint, request_error, status_error, ProviderStage},
};

pub const ANTHROPIC_BASE_URL: &str = "https://api.anthropic.com/v1";

pub struct AnthropicLlmProvider {
    client: Client,
    base_url: String,
    api_key: Option<String>,
}

impl AnthropicLlmProvider {
    pub fn new(base_url: Option<String>, api_key: Option<String>) -> EarResult<Self> {
        let base_url = base_url.unwrap_or_else(|| ANTHROPIC_BASE_URL.to_string());
        crate::http::validate_base_url(&base_url)?;
        let client = Client::builder()
            .user_agent(concat!("Ear/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|error| EarError::Llm(format!("failed to create HTTP client: {error}")))?;
        Ok(Self {
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
            api_key,
        })
    }

    fn authorize(&self, builder: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let builder = builder.header("anthropic-version", "2023-06-01");
        if let Some(api_key) = self.api_key.as_ref().filter(|key| !key.is_empty()) {
            builder.header("x-api-key", api_key)
        } else {
            builder
        }
    }
}

#[async_trait]
impl LlmProvider for AnthropicLlmProvider {
    fn id(&self) -> &str {
        "anthropic"
    }

    async fn complete(&self, request: LlmRequest) -> EarResult<LlmResponse> {
        let started = Instant::now();
        let payload = json!({
            "model": request.model_id,
            "max_tokens": request.max_tokens.unwrap_or(4_096),
            "system": request.system_prompt,
            "messages": [{ "role": "user", "content": request.user_prompt }]
        });
        let url = endpoint(&self.base_url, "messages")?;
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
            .get("content")
            .and_then(Value::as_array)
            .map(|content| {
                content
                    .iter()
                    .filter(|part| part.get("type").and_then(Value::as_str) == Some("text"))
                    .filter_map(|part| part.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("")
            })
            .filter(|text| !text.is_empty())
            .ok_or_else(|| EarError::Llm("response is missing text content".to_string()))?;
        let usage = payload.get("usage").cloned().unwrap_or_default();
        Ok(LlmResponse {
            text,
            usage: TokenUsage {
                input_tokens: usage.get("input_tokens").and_then(Value::as_u64),
                output_tokens: usage.get("output_tokens").and_then(Value::as_u64),
            },
            latency_ms: started.elapsed().as_millis() as u64,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{MockHttpServer, MockResponse};

    #[tokio::test]
    async fn anthropic_messages_extract_text_tokens_and_headers() {
        let server = MockHttpServer::start(vec![MockResponse::json(
            200,
            r#"{"content":[{"type":"text","text":"clean "},{"type":"text","text":"email"}],"usage":{"input_tokens":8,"output_tokens":2}}"#,
        )]);
        let provider = AnthropicLlmProvider::new(
            Some(format!("{}/v1", server.url())),
            Some("test-key".to_string()),
        )
        .expect("provider");
        let response = provider
            .complete(LlmRequest {
                model_id: "claude-haiku-4-5".to_string(),
                system_prompt: "System guardrail".to_string(),
                user_prompt: "Spoken text".to_string(),
                max_tokens: Some(1),
            })
            .await
            .expect("completion");
        assert_eq!(response.text, "clean email");
        assert_eq!(response.usage.input_tokens, Some(8));
        assert_eq!(response.usage.output_tokens, Some(2));

        let requests = server.requests();
        let request = &requests[0];
        assert_eq!(request.path, "/v1/messages");
        assert_eq!(request.header("x-api-key"), Some("test-key"));
        assert_eq!(request.header("anthropic-version"), Some("2023-06-01"));
        let payload: Value = serde_json::from_slice(&request.body).expect("request JSON");
        assert_eq!(payload["max_tokens"], 1);
        assert_eq!(payload["system"], "System guardrail");
        assert_eq!(payload["messages"][0]["content"], "Spoken text");
    }
}
