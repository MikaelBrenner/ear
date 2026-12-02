use std::time::{Duration, Instant};

use async_trait::async_trait;
use reqwest::{multipart, Client};
use serde_json::Value;

use super::{SttProvider, SttRequest, SttResponse};
use crate::{
    error::{EarError, EarResult},
    http::{endpoint, request_error, status_error, ProviderStage},
};

pub const OPENAI_STT_BASE_URL: &str = "https://api.openai.com/v1";

pub struct OpenAiSttProvider {
    id: String,
    client: Client,
    base_url: String,
    api_key: Option<String>,
}

impl OpenAiSttProvider {
    pub fn openai(api_key: Option<String>) -> Self {
        Self::new("openai", OPENAI_STT_BASE_URL, api_key)
            .expect("the built-in OpenAI STT URL is valid")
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
            .map_err(|error| EarError::Stt(format!("failed to create HTTP client: {error}")))?;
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
impl SttProvider for OpenAiSttProvider {
    fn id(&self) -> &str {
        &self.id
    }

    async fn transcribe(&self, request: SttRequest) -> EarResult<SttResponse> {
        let started = Instant::now();
        let wav = request.audio.to_wav_bytes()?;
        let file = multipart::Part::bytes(wav)
            .file_name("dictation.wav")
            .mime_str("audio/wav")
            .map_err(|error| EarError::Stt(format!("failed to prepare WAV upload: {error}")))?;
        let mut form = multipart::Form::new()
            .text("model", request.model_id.clone())
            .part("file", file);
        if !request.vocabulary_hints.is_empty() {
            form = form.text("prompt", request.vocabulary_hints.join(" "));
        }
        if request.language != "auto" && !request.language.trim().is_empty() {
            form = form.text("language", request.language.clone());
        }
        let endpoint_path = if request.translate_to_english {
            "audio/translations"
        } else {
            "audio/transcriptions"
        };
        let url = endpoint(&self.base_url, endpoint_path)?;
        let response = self
            .authorize(self.client.post(url).multipart(form))
            .send()
            .await
            .map_err(|error| request_error(ProviderStage::Stt, error))?;
        let status = response.status();
        if !status.is_success() {
            return Err(status_error(ProviderStage::Stt, status));
        }
        let payload = response
            .json::<Value>()
            .await
            .map_err(|error| request_error(ProviderStage::Stt, error))?;
        let text = payload
            .get("text")
            .and_then(Value::as_str)
            .ok_or_else(|| EarError::Stt("response is missing transcript text".to_string()))?
            .to_string();
        Ok(SttResponse {
            text,
            detected_language: payload
                .get("language")
                .and_then(Value::as_str)
                .map(ToOwned::to_owned),
            latency_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn test_connection(&self, _model_id: &str) -> EarResult<u64> {
        let started = Instant::now();
        let url = endpoint(&self.base_url, "models")?;
        let response = self
            .authorize(self.client.get(url))
            .send()
            .await
            .map_err(|error| request_error(ProviderStage::Stt, error))?;
        let status = response.status();
        if !status.is_success() {
            return Err(status_error(ProviderStage::Stt, status));
        }
        Ok(started.elapsed().as_millis() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        audio::AudioClip,
        test_support::{MockHttpServer, MockResponse},
    };

    fn request(translate: bool) -> SttRequest {
        SttRequest {
            audio: AudioClip::new(vec![0.1; 160]),
            model_id: "gpt-4o-mini-transcribe".to_string(),
            language: "en".to_string(),
            translate_to_english: translate,
            vocabulary_hints: vec!["Ear".to_string(), "OpenAI".to_string()],
        }
    }

    #[tokio::test]
    async fn multipart_upload_contains_model_language_vocabulary_and_wav() {
        let server = MockHttpServer::start(vec![MockResponse::json(
            200,
            r#"{"text":"hello world","language":"en"}"#,
        )]);
        let provider = OpenAiSttProvider::openai_compatible(
            "openai",
            format!("{}/v1", server.url()),
            Some("test-key".to_string()),
        )
        .expect("provider");
        let response = provider
            .transcribe(request(false))
            .await
            .expect("transcription");
        assert_eq!(response.text, "hello world");
        assert_eq!(response.detected_language.as_deref(), Some("en"));

        let requests = server.requests();
        assert_eq!(requests.len(), 1);
        let request = &requests[0];
        assert_eq!(request.method, "POST");
        assert_eq!(request.path, "/v1/audio/transcriptions");
        assert_eq!(request.header("authorization"), Some("Bearer test-key"));
        assert!(request
            .header("content-type")
            .expect("content type")
            .starts_with("multipart/form-data; boundary="));
        let body = request.body_text();
        assert!(body.contains("gpt-4o-mini-transcribe"));
        assert!(body.contains("Ear OpenAI"));
        assert!(body.contains("language"));
        assert!(body.contains("dictation.wav"));
        assert!(body.contains("RIFF"));
    }

    #[tokio::test]
    async fn translation_uses_translations_endpoint() {
        let server = MockHttpServer::start(vec![MockResponse::json(200, r#"{"text":"english"}"#)]);
        let provider =
            OpenAiSttProvider::openai_compatible("openai", format!("{}/v1", server.url()), None)
                .expect("provider");
        let response = provider
            .transcribe(request(true))
            .await
            .expect("translation");
        assert_eq!(response.text, "english");
        let requests = server.requests();
        assert_eq!(requests[0].path, "/v1/audio/translations");
        assert_eq!(requests[0].header("authorization"), None);
    }

    #[tokio::test]
    async fn http_errors_do_not_include_response_body() {
        let server = MockHttpServer::start(vec![MockResponse::json(
            401,
            r#"{"error":"sensitive-response-body"}"#,
        )]);
        let provider = OpenAiSttProvider::openai_compatible(
            "openai",
            format!("{}/v1", server.url()),
            Some("test-key".to_string()),
        )
        .expect("provider");
        let error = provider
            .transcribe(request(false))
            .await
            .expect_err("HTTP failure");
        let message = error.to_string();
        assert!(message.contains("401"));
        assert!(!message.contains("sensitive-response-body"));
    }

    #[tokio::test]
    async fn connection_test_uses_models_endpoint() {
        let server = MockHttpServer::start(vec![MockResponse::json(200, r#"{"data":[]}"#)]);
        let provider = OpenAiSttProvider::openai_compatible(
            "openai",
            format!("{}/v1", server.url()),
            Some("test-key".to_string()),
        )
        .expect("provider");
        provider.test_connection("model").await.expect("connection");
        assert_eq!(server.requests()[0].path, "/v1/models");
    }
}
