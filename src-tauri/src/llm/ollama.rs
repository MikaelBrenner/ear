use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use serde_json::Value;

use super::{LlmProvider, LlmRequest, LlmResponse, OpenAiLlmProvider};
use crate::{
    error::{EarError, EarResult},
    http::{endpoint, request_error, status_error, ProviderStage},
};

pub const OLLAMA_BASE_URL: &str = "http://localhost:11434";

pub struct OllamaLlmProvider {
    inner: OpenAiLlmProvider,
    client: Client,
    base_url: String,
}

impl OllamaLlmProvider {
    pub fn new(base_url: Option<String>) -> EarResult<Self> {
        let base_url = base_url.unwrap_or_else(|| OLLAMA_BASE_URL.to_string());
        crate::http::validate_base_url(&base_url)?;
        let chat_base_url = format!("{}/v1", base_url.trim_end_matches('/'));
        let inner = OpenAiLlmProvider::openai_compatible("ollama", chat_base_url, None)?;
        let client = Client::builder()
            .user_agent(concat!("Ear/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(10))
            .build()
            .map_err(|error| EarError::Llm(format!("failed to create HTTP client: {error}")))?;
        Ok(Self {
            inner,
            client,
            base_url: base_url.trim_end_matches('/').to_string(),
        })
    }

    pub async fn discover_models(&self) -> EarResult<Vec<String>> {
        let url = endpoint(&self.base_url, "api/tags")?;
        let response = self
            .client
            .get(url)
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
        let mut models = payload
            .get("models")
            .and_then(Value::as_array)
            .map(|models| {
                models
                    .iter()
                    .filter_map(|model| model.get("name").and_then(Value::as_str))
                    .map(ToOwned::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        models.sort();
        models.dedup();
        Ok(models)
    }
}

#[async_trait]
impl LlmProvider for OllamaLlmProvider {
    fn id(&self) -> &str {
        self.inner.id()
    }

    async fn complete(&self, request: LlmRequest) -> EarResult<LlmResponse> {
        self.inner.complete(request).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        llm::TokenUsage,
        test_support::{MockHttpServer, MockResponse},
    };

    #[tokio::test]
    async fn ollama_discovers_models_and_uses_openai_chat() {
        let server = MockHttpServer::start(vec![
            MockResponse::json(
                200,
                r#"{"models":[{"name":"qwen2.5:3b"},{"name":"llama3.2:3b"}]}"#,
            ),
            MockResponse::json(
                200,
                r#"{"choices":[{"message":{"content":"local text"}}],"usage":{"prompt_tokens":4,"completion_tokens":2}}"#,
            ),
        ]);
        let provider = OllamaLlmProvider::new(Some(server.url())).expect("provider");
        let models = provider.discover_models().await.expect("discovery");
        assert_eq!(models, vec!["llama3.2:3b", "qwen2.5:3b"]);
        let response = provider
            .complete(LlmRequest {
                model_id: "qwen2.5:3b".to_string(),
                system_prompt: "System".to_string(),
                user_prompt: "User".to_string(),
                max_tokens: None,
            })
            .await
            .expect("completion");
        assert_eq!(response.text, "local text");
        assert_eq!(
            response.usage,
            TokenUsage {
                input_tokens: Some(4),
                output_tokens: Some(2)
            }
        );

        let requests = server.requests();
        assert_eq!(requests[0].path, "/api/tags");
        assert_eq!(requests[0].method, "GET");
        assert_eq!(requests[1].path, "/v1/chat/completions");
        assert_eq!(requests[1].method, "POST");
    }
}
