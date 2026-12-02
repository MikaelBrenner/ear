use std::sync::Arc;

use crate::{
    domain::{ProviderCapability, ProviderConfig, ProviderKind, SttProviderKind, VoiceModelRef},
    error::{EarError, EarResult},
    llm::{
        AnthropicLlmProvider, GeminiLlmProvider, LlmProvider, OllamaLlmProvider, OpenAiLlmProvider,
    },
    models::ModelManager,
    platform::SecretStore,
    stt::{
        GeminiSttProvider, LocalParakeetProvider, LocalWhisperProvider, OpenAiSttProvider,
        SttProvider,
    },
};

pub fn stt_provider(
    config: &ProviderConfig,
    secrets: &dyn SecretStore,
) -> EarResult<Arc<dyn SttProvider>> {
    stt_provider_with_models(config, secrets, None)
}

pub fn stt_provider_with_models(
    config: &ProviderConfig,
    secrets: &dyn SecretStore,
    models: Option<Arc<ModelManager>>,
) -> EarResult<Arc<dyn SttProvider>> {
    require_capability(config, ProviderCapability::Stt)?;
    let api_key = provider_api_key(config, secrets)?;
    match config.kind {
        ProviderKind::Openai => {
            if let Some(base_url) = &config.base_url {
                Ok(Arc::new(OpenAiSttProvider::openai_compatible(
                    config.id.clone(),
                    base_url.clone(),
                    api_key,
                )?))
            } else {
                Ok(Arc::new(OpenAiSttProvider::openai(api_key)))
            }
        }
        ProviderKind::Gemini => Ok(Arc::new(GeminiSttProvider::new(
            config.base_url.clone(),
            api_key,
        )?)),
        ProviderKind::OpenaiCompat => Ok(Arc::new(OpenAiSttProvider::openai_compatible(
            config.id.clone(),
            required_base_url(config)?,
            api_key,
        )?)),
        ProviderKind::LocalWhisper => {
            let models = models
                .ok_or_else(|| EarError::Model("local model manager is unavailable".to_string()))?;
            Ok(Arc::new(LocalWhisperProvider::new(models)))
        }
        ProviderKind::LocalParakeet => {
            let models = models
                .ok_or_else(|| EarError::Model("local model manager is unavailable".to_string()))?;
            Ok(Arc::new(LocalParakeetProvider::new(models)))
        }
        _ => Err(EarError::Config(format!(
            "provider '{}' does not support STT",
            config.id
        ))),
    }
}

pub fn resolve_stt_provider(
    voice_model: &VoiceModelRef,
    providers: &[ProviderConfig],
    secrets: &dyn SecretStore,
    models: Option<Arc<ModelManager>>,
) -> EarResult<Arc<dyn SttProvider>> {
    if let Some(config) = providers
        .iter()
        .find(|provider| provider.id == voice_model.provider_id)
    {
        return stt_provider_with_models(config, secrets, models);
    }
    match voice_model.provider_kind {
        SttProviderKind::LocalWhisper => {
            let models = models
                .ok_or_else(|| EarError::Model("local model manager is unavailable".to_string()))?;
            Ok(Arc::new(LocalWhisperProvider::new(models)))
        }
        SttProviderKind::LocalParakeet => {
            let models = models
                .ok_or_else(|| EarError::Model("local model manager is unavailable".to_string()))?;
            Ok(Arc::new(LocalParakeetProvider::new(models)))
        }
        _ => Err(EarError::Config(format!(
            "STT provider '{}' is not configured",
            voice_model.provider_id
        ))),
    }
}

pub fn llm_provider(
    config: &ProviderConfig,
    secrets: &dyn SecretStore,
) -> EarResult<Arc<dyn LlmProvider>> {
    require_capability(config, ProviderCapability::Llm)?;
    let api_key = provider_api_key(config, secrets)?;
    match config.kind {
        ProviderKind::Openai => {
            if let Some(base_url) = &config.base_url {
                Ok(Arc::new(OpenAiLlmProvider::openai_compatible(
                    config.id.clone(),
                    base_url.clone(),
                    api_key,
                )?))
            } else {
                Ok(Arc::new(OpenAiLlmProvider::openai(api_key)))
            }
        }
        ProviderKind::Anthropic => Ok(Arc::new(AnthropicLlmProvider::new(
            config.base_url.clone(),
            api_key,
        )?)),
        ProviderKind::Gemini => Ok(Arc::new(GeminiLlmProvider::new(
            config.base_url.clone(),
            api_key,
        )?)),
        ProviderKind::Ollama => Ok(Arc::new(OllamaLlmProvider::new(config.base_url.clone())?)),
        ProviderKind::OpenaiCompat => Ok(Arc::new(OpenAiLlmProvider::openai_compatible(
            config.id.clone(),
            required_base_url(config)?,
            api_key,
        )?)),
        _ => Err(EarError::Config(format!(
            "provider '{}' does not support LLM",
            config.id
        ))),
    }
}

pub fn provider_api_key(
    config: &ProviderConfig,
    secrets: &dyn SecretStore,
) -> EarResult<Option<String>> {
    let api_key = secrets.get_secret(&config.id)?;
    if config.requires_api_key && api_key.as_deref().unwrap_or("").trim().is_empty() {
        return Err(EarError::Config(format!(
            "an API key is required for provider '{}'",
            config.id
        )));
    }
    Ok(api_key.filter(|key| !key.is_empty()))
}

fn require_capability(config: &ProviderConfig, capability: ProviderCapability) -> EarResult<()> {
    if config.capabilities.contains(&capability) {
        Ok(())
    } else {
        Err(EarError::Config(format!(
            "provider '{}' lacks the {:?} capability",
            config.id, capability
        )))
    }
}

fn required_base_url(config: &ProviderConfig) -> EarResult<String> {
    config
        .base_url
        .as_ref()
        .filter(|url| !url.trim().is_empty())
        .cloned()
        .ok_or_else(|| {
            EarError::Config(format!(
                "a base URL is required for custom provider '{}'",
                config.id
            ))
        })
}

#[cfg(test)]
mod tests {
    use std::{collections::HashMap, sync::Mutex};

    use super::*;
    use crate::{domain::ProviderKind, error::EarError, platform::SecretStore};

    #[derive(Default)]
    struct MockSecrets(Mutex<HashMap<String, String>>);

    impl SecretStore for MockSecrets {
        fn set_secret(&self, key: &str, value: &str) -> EarResult<()> {
            self.values()
                .lock()
                .expect("secrets")
                .insert(key.to_string(), value.to_string());
            Ok(())
        }
        fn get_secret(&self, key: &str) -> EarResult<Option<String>> {
            Ok(self.values().lock().expect("secrets").get(key).cloned())
        }
        fn delete_secret(&self, key: &str) -> EarResult<()> {
            self.values().lock().expect("secrets").remove(key);
            Ok(())
        }
        fn has_secret(&self, key: &str) -> EarResult<bool> {
            Ok(self.values().lock().expect("secrets").contains_key(key))
        }
    }

    impl MockSecrets {
        fn values(&self) -> &Mutex<HashMap<String, String>> {
            &self.0
        }
    }

    fn config() -> ProviderConfig {
        ProviderConfig {
            id: "openai".to_string(),
            display_name: "OpenAI".to_string(),
            kind: ProviderKind::Openai,
            capabilities: vec![ProviderCapability::Stt, ProviderCapability::Llm],
            base_url: None,
            default_model: Some("gpt-4.1-mini".to_string()),
            requires_api_key: true,
            has_api_key: false,
        }
    }

    #[test]
    fn missing_required_secret_is_a_config_error_not_a_leak() {
        let error = provider_api_key(&config(), &MockSecrets::default()).expect_err("missing key");
        assert!(matches!(error, EarError::Config(_)));
        assert!(!error.to_string().contains("test-key"));
    }
}
