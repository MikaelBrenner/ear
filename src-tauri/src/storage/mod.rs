mod history;
mod json;
pub(crate) mod seeds;

use std::path::PathBuf;

use chrono::{DateTime, Utc};

pub use self::history::SqliteHistoryStore;
pub use self::json::JsonConfigStore;
use crate::domain::{
    AppSettings, DictationRecord, HistoryQuery, Mode, ProviderConfig, ReplacementRule,
    RetentionConfig, UsageSummary, VocabularyEntry,
};
use crate::error::{EarError, EarResult};

/// Persistent SQLite FTS5 dictation history contract.
pub trait HistoryStore: Send + Sync {
    fn insert(&self, record: &DictationRecord) -> EarResult<()>;
    fn update(&self, record: &DictationRecord) -> EarResult<()>;
    fn get_by_id(&self, id: &str) -> EarResult<Option<DictationRecord>>;
    fn search(&self, query: &HistoryQuery) -> EarResult<Vec<DictationRecord>>;
    fn delete(&self, id: &str) -> EarResult<bool>;
    fn clear(&self) -> EarResult<u64>;
    fn usage_summary(&self) -> EarResult<UsageSummary>;
    fn purge_retention(&self, retention: &RetentionConfig, now: DateTime<Utc>) -> EarResult<u64>;
    fn purge_retention_audio_paths(
        &self,
        retention: &RetentionConfig,
        now: DateTime<Utc>,
    ) -> EarResult<Vec<Option<String>>> {
        let _ = (retention, now);
        Ok(Vec::new())
    }
    fn clear_audio_paths(&self) -> EarResult<Vec<String>> {
        Ok(Vec::new())
    }
}

/// Portable JSON file-backed configuration contract.
pub trait ConfigStore: Send + Sync {
    fn load_settings(&self) -> EarResult<AppSettings>;
    fn save_settings(&self, settings: &AppSettings) -> EarResult<()>;
    fn load_pricing(&self) -> EarResult<serde_json::Value>;
    fn list_modes(&self) -> EarResult<Vec<Mode>>;
    fn save_mode(&self, mode: &Mode) -> EarResult<()>;
    fn delete_mode(&self, mode_id: &str) -> EarResult<()>;
    fn list_providers(&self) -> EarResult<Vec<ProviderConfig>>;
    fn save_provider(&self, provider: &ProviderConfig) -> EarResult<()>;
    fn load_vocabulary(&self) -> EarResult<Vec<VocabularyEntry>>;
    fn save_vocabulary(&self, entries: &[VocabularyEntry]) -> EarResult<()>;
    fn load_replacements(&self) -> EarResult<Vec<ReplacementRule>>;
    fn save_replacements(&self, rules: &[ReplacementRule]) -> EarResult<()>;
}

pub fn default_data_dir() -> EarResult<PathBuf> {
    directories::BaseDirs::new()
        .map(|dirs| dirs.data_dir().join("Ear"))
        .ok_or_else(|| EarError::Config("could not resolve the OS data directory".to_string()))
}
