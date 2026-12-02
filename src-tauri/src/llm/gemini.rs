use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::Client;
use serde_json::{json, Value};

use super::{LlmProvider, LlmRequest, LlmResponse, TokenUsage};
use crate::{
    error::{EarError, EarResult},
    http::{endpoint, request_error, status_error, ProviderStage},
};

pub const GEMINI_LLM_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

pub struct GeminiLlmProvider {
    client: Client,
    base_url: String,
    api_key: Option<String>,
}

impl GeminiLlmProvider {
    pub fn new(base_url: Option<String>, api_key: Option<String>) -> EarResult<Self> {
        let base_url = base_url.unwrap_or_else(|| GEMINI_LLM_BASE_URL.to_string());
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
        if let Some(api_key) = self.api_key.as_ref().filter(|key| !key.is_empty()) {
            builder.header("x-goog-api-key", api_key)
        } else {
            builder
        }
    }

    fn model_path(model_id: &str) -> EarResult<String> {
        if model_id.is_empty()
            || !model_id.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
            })
        {
            return Err(EarError::Config(
                "Gemini model ID contains unsupported characters".to_string(),
            ));
        }
        Ok(format!("models/{model_id}:generateContent"))
    }
}

#[async_trait]
impl LlmProvider for GeminiLlmProvider {
    fn id(&self) -> &str {
        "gemini"
    }

    async fn complete(&self, request: LlmRequest) -> EarResult<LlmResponse> {
        let started = Instant::now();
        let mut payload = json!({
            "system_instruction": {
                "parts": [{ "text": request.system_prompt }]
            },
            "contents": [{
                "role": "user",
                "parts": [{ "text": request.user_prompt }]
            }]
        });
        if let Some(max_tokens) = request.max_tokens {
            payload["generationConfig"] = json!({ "maxOutputTokens": max_tokens });
        }
        let url = endpoint(&self.base_url, &Self::model_path(&request.model_id)?)?;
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
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|candidates| candidates.first())
            .and_then(|candidate| candidate.get("content"))
            .and_then(|content| content.get("parts"))
            .and_then(Value::as_array)
            .map(|parts| {
                parts
                    .iter()
                    .filter_map(|part| part.get("text").and_then(Value::as_str))
                    .collect::<Vec<_>>()
                    .join("")
            })
            .filter(|text| !text.is_empty())
            .ok_or_else(|| EarError::Llm("response is missing generated text".to_string()))?;
        let usage = payload.get("usageMetadata").cloned().unwrap_or_default();
        Ok(LlmResponse {
            text,
            usage: TokenUsage {
                input_tokens: usage.get("promptTokenCount").and_then(Value::as_u64),
                output_tokens: usage.get("candidatesTokenCount").and_then(Value::as_u64),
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
    async fn gemini_extracts_text_and_token_usage() {
        let server = MockHttpServer::start(vec![MockResponse::json(
            200,
            r#"{"candidates":[{"content":{"parts":[{"text":"clean note"}]}}],"usageMetadata":{"promptTokenCount":9,"candidatesTokenCount":4}}"#,
        )]);
        let provider = GeminiLlmProvider::new(
            Some(format!("{}/v1beta", server.url())),
            Some("test-key".to_string()),
        )
        .expect("provider");
        let response = provider
            .complete(LlmRequest {
                model_id: "gemini-2.5-flash".to_string(),
                system_prompt: "System guardrail".to_string(),
                user_prompt: "Spoken text".to_string(),
                max_tokens: Some(1),
            })
            .await
            .expect("completion");
        assert_eq!(response.text, "clean note");
        assert_eq!(response.usage.input_tokens, Some(9));
        assert_eq!(response.usage.output_tokens, Some(4));

        let requests = server.requests();
        let request = &requests[0];
        assert_eq!(
            request.path,
            "/v1beta/models/gemini-2.5-flash:generateContent"
        );
        assert_eq!(request.header("x-goog-api-key"), Some("test-key"));
        let payload: Value = serde_json::from_slice(&request.body).expect("request JSON");
        assert_eq!(payload["generationConfig"]["maxOutputTokens"], 1);
        assert_eq!(
            payload["system_instruction"]["parts"][0]["text"],
            "System guardrail"
        );
        assert_eq!(payload["contents"][0]["parts"][0]["text"], "Spoken text");
    }
}
