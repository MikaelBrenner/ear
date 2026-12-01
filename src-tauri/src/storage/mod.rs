use crate::domain::{AppSettings, DictationRecord, Mode, ReplacementRule, VocabularyEntry};
use crate::error::EarResult;

/// Persistent SQLite FTS5 dictation history contract (implemented in Wave 1).
pub trait HistoryStore: Send + Sync {
    fn insert(&self, record: &DictationRecord) -> EarResult<()>;
    fn update(&self, record: &DictationRecord) -> EarResult<()>;
    fn get_by_id(&self, id: &str) -> EarResult<Option<DictationRecord>>;
    fn search(
        &self,
        query: Option<&str>,
        limit: usize,
        offset: usize,
    ) -> EarResult<Vec<DictationRecord>>;
    fn delete(&self, id: &str) -> EarResult<()>;
}

/// Portable JSON file-backed configuration contract (implemented in Wave 1).
pub trait ConfigStore: Send + Sync {
    fn load_settings(&self) -> EarResult<AppSettings>;
    fn save_settings(&self, settings: &AppSettings) -> EarResult<()>;
    fn list_modes(&self) -> EarResult<Vec<Mode>>;
    fn save_mode(&self, mode: &Mode) -> EarResult<()>;
    fn delete_mode(&self, mode_id: &str) -> EarResult<()>;
    fn load_vocabulary(&self) -> EarResult<Vec<VocabularyEntry>>;
    fn save_vocabulary(&self, entries: &[VocabularyEntry]) -> EarResult<()>;
    fn load_replacements(&self) -> EarResult<Vec<ReplacementRule>>;
    fn save_replacements(&self, rules: &[ReplacementRule]) -> EarResult<()>;
}
