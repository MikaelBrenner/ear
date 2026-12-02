use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::{engine::general_purpose::STANDARD as BASE64_STANDARD, Engine};
use reqwest::Client;
use serde_json::{json, Value};

use super::{SttProvider, SttRequest, SttResponse};
use crate::{
    error::{EarError, EarResult},
    http::{endpoint, request_error, status_error, ProviderStage},
};

pub const GEMINI_STT_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

pub struct GeminiSttProvider {
    client: Client,
    base_url: String,
    api_key: Option<String>,
}

impl GeminiSttProvider {
    pub fn new(base_url: Option<String>, api_key: Option<String>) -> EarResult<Self> {
        let base_url = base_url.unwrap_or_else(|| GEMINI_STT_BASE_URL.to_string());
        crate::http::validate_base_url(&base_url)?;
        let client = Client::builder()
            .user_agent(concat!("Ear/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(90))
            .build()
            .map_err(|error| EarError::Stt(format!("failed to create HTTP client: {error}")))?;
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

    fn model_path(model_id: &str, suffix: &str) -> EarResult<String> {
        if model_id.is_empty()
            || !model_id.chars().all(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.')
            })
        {
            return Err(EarError::Config(
                "Gemini model ID contains unsupported characters".to_string(),
            ));
        }
        if suffix.is_empty() {
            Ok(format!("models/{model_id}"))
        } else {
            Ok(format!("models/{model_id}:{suffix}"))
        }
    }

    fn system_instruction(request: &SttRequest) -> String {
        let mut instruction = String::from(
            "You are a speech-to-text engine. Transcribe the supplied audio accurately. Return only the verbatim transcript with natural punctuation and no commentary. ",
        );
        if request.translate_to_english {
            instruction.push_str("Translate the speech to English. ");
        } else {
            instruction.push_str("Preserve the original spoken language. ");
        }
        if request.language != "auto" && !request.language.trim().is_empty() {
            instruction.push_str(&format!(
                "The expected spoken language code is {}. ",
                request.language
            ));
        }
        if !request.vocabulary_hints.is_empty() {
            instruction.push_str(&format!(
                "Prefer these exact spellings when phonetically matched: {}.",
                request.vocabulary_hints.join(", ")
            ));
        }
        instruction
    }
}

#[async_trait]
impl SttProvider for GeminiSttProvider {
    fn id(&self) -> &str {
        "gemini"
    }

    async fn transcribe(&self, request: SttRequest) -> EarResult<SttResponse> {
        let started = Instant::now();
        let audio = BASE64_STANDARD.encode(request.audio.to_wav_bytes()?);
        let payload = json!({
            "system_instruction": {
                "parts": [{ "text": Self::system_instruction(&request) }]
            },
            "contents": [{
                "role": "user",
                "parts": [
                    { "text": "Transcribe this audio." },
                    {
                        "inline_data": {
                            "mime_type": "audio/wav",
                            "data": audio
                        }
                    }
                ]
            }],
            "generationConfig": {
                "responseMimeType": "text/plain"
            }
        });
        let url = endpoint(
            &self.base_url,
            &Self::model_path(&request.model_id, "generateContent")?,
        )?;
        let response = self
            .authorize(self.client.post(url).json(&payload))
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
            .ok_or_else(|| EarError::Stt("response is missing generated text".to_string()))?;
        Ok(SttResponse {
            text,
            detected_language: None,
            latency_ms: started.elapsed().as_millis() as u64,
        })
    }

    async fn test_connection(&self, model_id: &str) -> EarResult<u64> {
        let started = Instant::now();
        let url = endpoint(&self.base_url, &Self::model_path(model_id, "")?)?;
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

    fn request() -> SttRequest {
        SttRequest {
            audio: AudioClip::new(vec![0.1; 160]),
            model_id: "gemini-2.5-flash".to_string(),
            language: "en".to_string(),
            translate_to_english: false,
            vocabulary_hints: vec!["Ear".to_string(), "Gemini".to_string()],
        }
    }

    #[tokio::test]
    async fn json_upload_contains_inline_wav_and_vocabulary_instruction() {
        let server = MockHttpServer::start(vec![MockResponse::json(
            200,
            r#"{"candidates":[{"content":{"parts":[{"text":"hello gemini"}]}}]}"#,
        )]);
        let provider = GeminiSttProvider::new(
            Some(format!("{}/v1beta", server.url())),
            Some("test-key".to_string()),
        )
        .expect("provider");
        let response = provider.transcribe(request()).await.expect("transcription");
        assert_eq!(response.text, "hello gemini");

        let requests = server.requests();
        let request = &requests[0];
        assert_eq!(request.method, "POST");
        assert_eq!(
            request.path,
            "/v1beta/models/gemini-2.5-flash:generateContent"
        );
        assert_eq!(request.header("x-goog-api-key"), Some("test-key"));
        let payload: Value = serde_json::from_slice(&request.body).expect("request JSON");
        assert_eq!(
            payload["contents"][0]["parts"][1]["inline_data"]["mime_type"],
            "audio/wav"
        );
        let encoded_audio = payload["contents"][0]["parts"][1]["inline_data"]["data"]
            .as_str()
            .expect("audio data");
        let decoded_audio = BASE64_STANDARD.decode(encoded_audio).expect("WAV base64");
        assert_eq!(&decoded_audio[..4], b"RIFF");
        let instruction = payload["system_instruction"]["parts"][0]["text"]
            .as_str()
            .expect("instruction");
        assert!(instruction.contains("Ear, Gemini"));
        assert!(instruction.contains("language code is en"));
    }

    #[tokio::test]
    async fn http_errors_do_not_include_response_body() {
        let server = MockHttpServer::start(vec![MockResponse::json(
            403,
            r#"{"error":"sensitive-response-body"}"#,
        )]);
        let provider = GeminiSttProvider::new(
            Some(format!("{}/v1beta", server.url())),
            Some("test-key".to_string()),
        )
        .expect("provider");
        let error = provider
            .transcribe(request())
            .await
            .expect_err("HTTP failure");
        let message = error.to_string();
        assert!(message.contains("403"));
        assert!(!message.contains("sensitive-response-body"));
    }

    #[tokio::test]
    async fn connection_test_uses_model_metadata() {
        let server = MockHttpServer::start(vec![MockResponse::json(
            200,
            r#"{"name":"models/gemini-2.5-flash"}"#,
        )]);
        let provider = GeminiSttProvider::new(
            Some(format!("{}/v1beta", server.url())),
            Some("test-key".to_string()),
        )
        .expect("provider");
        provider
            .test_connection("gemini-2.5-flash")
            .await
            .expect("connection");
        assert_eq!(server.requests()[0].path, "/v1beta/models/gemini-2.5-flash");
    }
}
