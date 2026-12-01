use serde::Serialize;
use thiserror::Error;

/// Unified backend error type serialized safely across Tauri IPC.
#[derive(Debug, Error)]
pub enum EarError {
    #[error("configuration error: {0}")]
    Config(String),

    #[error("storage error: {0}")]
    Storage(String),

    #[error("secret store error: {0}")]
    Secret(String),

    #[error("audio error: {0}")]
    Audio(String),

    #[error("speech-to-text error: {0}")]
    Stt(String),

    #[error("language model error: {0}")]
    Llm(String),

    #[error("model manager error: {0}")]
    Model(String),

    #[error("platform integration error: {0}")]
    Platform(String),

    #[error("invalid pipeline transition: {0}")]
    InvalidTransition(String),

    #[error("not implemented yet: {0}")]
    NotImplemented(&'static str),
}

impl Serialize for EarError {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

pub type EarResult<T> = Result<T, EarError>;

impl From<rusqlite::Error> for EarError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Storage(error.to_string())
    }
}

impl From<serde_json::Error> for EarError {
    fn from(error: serde_json::Error) -> Self {
        Self::Config(error.to_string())
    }
}
