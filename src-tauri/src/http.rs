use reqwest::{StatusCode, Url};

use crate::error::{EarError, EarResult};

#[derive(Debug, Clone, Copy)]
pub(crate) enum ProviderStage {
    Stt,
    Llm,
}

pub(crate) fn validate_base_url(value: &str) -> EarResult<Url> {
    let url = Url::parse(value.trim())
        .map_err(|error| EarError::Config(format!("invalid provider base URL: {error}")))?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(EarError::Config(
            "provider base URL must be an absolute HTTP(S) URL".to_string(),
        ));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(EarError::Config(
            "provider base URL must not contain credentials".to_string(),
        ));
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err(EarError::Config(
            "provider base URL must not contain query parameters or fragments".to_string(),
        ));
    }
    Ok(url)
}

pub(crate) fn endpoint(base_url: &str, path: &str) -> EarResult<Url> {
    let mut url = validate_base_url(base_url)?;
    let base_path = url.path().trim_end_matches('/');
    let suffix = path.trim_start_matches('/');
    url.set_path(&format!("{base_path}/{suffix}"));
    Ok(url)
}

pub(crate) fn request_error(stage: ProviderStage, error: reqwest::Error) -> EarError {
    match stage {
        ProviderStage::Stt => EarError::Stt(format!("provider request failed: {error}")),
        ProviderStage::Llm => EarError::Llm(format!("provider request failed: {error}")),
    }
}

pub(crate) fn status_error(stage: ProviderStage, status: StatusCode) -> EarError {
    match stage {
        ProviderStage::Stt => EarError::Stt(format!(
            "speech-to-text provider returned HTTP {}",
            status.as_u16()
        )),
        ProviderStage::Llm => EarError::Llm(format!(
            "language model provider returned HTTP {}",
            status.as_u16()
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_urls_and_joins_paths_without_losing_v1_prefix() {
        let url = endpoint("http://localhost:1234/v1/", "/chat/completions").expect("endpoint");
        assert_eq!(url.as_str(), "http://localhost:1234/v1/chat/completions");
        for invalid in [
            "not a url",
            "ftp://localhost/file",
            "https://user:secret@example.com/v1",
            "https://example.com/v1?apiKey=secret",
        ] {
            assert!(validate_base_url(invalid).is_err(), "accepted {invalid}");
        }
    }
}
