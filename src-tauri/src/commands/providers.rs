use std::time::Instant;

use tauri::State;

use crate::{
    domain::{ProviderCapability, ProviderConnectionResult, ProviderKind},
    error::{EarError, EarResult},
    llm::OllamaLlmProvider,
    providers::{llm_provider, stt_provider_with_models},
    AppState,
};

#[tauri::command]
pub async fn test_provider_connection(
    provider_id: String,
    state: State<'_, AppState>,
) -> Result<ProviderConnectionResult, String> {
    let started = Instant::now();
    let config = state.config.clone();
    let secrets = state.secrets.clone();
    let models = state.models.clone();
    let lookup_id = provider_id.clone();
    let result = async move {
        let providers = config.list_providers()?;
        let provider = providers
            .iter()
            .find(|provider| provider.id == lookup_id)
            .ok_or_else(|| EarError::Config("provider is not configured".to_string()))?;
        let model_id = connection_model(provider)?;
        if provider.capabilities.contains(&ProviderCapability::Llm) {
            llm_provider(provider, secrets.as_ref())?
                .test_connection(&model_id)
                .await
        } else {
            stt_provider_with_models(provider, secrets.as_ref(), Some(models))?
                .test_connection(&model_id)
                .await
        }
    }
    .await;

    match result {
        Ok(latency_ms) => Ok(ProviderConnectionResult {
            provider_id,
            success: true,
            latency_ms,
            error: None,
        }),
        Err(error) => Ok(ProviderConnectionResult {
            provider_id,
            success: false,
            latency_ms: started.elapsed().as_millis() as u64,
            error: Some(error.to_string()),
        }),
    }
}

#[tauri::command]
pub async fn discover_ollama_models(base_url: Option<String>) -> Result<Vec<String>, String> {
    OllamaLlmProvider::new(base_url)
        .map_err(ipc_error)?
        .discover_models()
        .await
        .map_err(ipc_error)
}

fn connection_model(config: &crate::domain::ProviderConfig) -> EarResult<String> {
    if let Some(model) = config
        .default_model
        .as_ref()
        .filter(|model| !model.trim().is_empty())
    {
        return Ok(model.clone());
    }
    match config.kind {
        ProviderKind::Openai if config.capabilities.contains(&ProviderCapability::Llm) => {
            Ok("gpt-4.1-mini".to_string())
        }
        ProviderKind::Openai => Ok("gpt-4o-mini-transcribe".to_string()),
        ProviderKind::Anthropic => Ok("claude-haiku-4-5".to_string()),
        ProviderKind::Gemini => Ok("gemini-2.5-flash".to_string()),
        ProviderKind::Ollama => Ok("llama3.2:3b".to_string()),
        ProviderKind::LocalWhisper => Ok("whisper-large-v3-turbo-q5".to_string()),
        ProviderKind::LocalParakeet => Ok("parakeet-tdt-0.6b-v2-int8".to_string()),
        ProviderKind::OpenaiCompat => Err(EarError::Config(
            "a default model is required for a custom provider".to_string(),
        )),
    }
}

fn ipc_error(error: impl Into<EarError>) -> String {
    error.into().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn connection_result_uses_camel_case_and_omits_success_error() {
        let success = serde_json::to_value(ProviderConnectionResult {
            provider_id: "openai".to_string(),
            success: true,
            latency_ms: 12,
            error: None,
        })
        .expect("serialize result");
        assert_eq!(success["providerId"], "openai");
        assert_eq!(success["latencyMs"], 12);
        assert!(success.get("error").is_none());
    }
}
