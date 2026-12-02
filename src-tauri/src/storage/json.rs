use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
};

use serde::{de::DeserializeOwned, Serialize};
use tempfile::NamedTempFile;

use super::{
    seeds::{default_pricing, starter_modes, STARTER_MODE_IDS},
    ConfigStore,
};
use crate::{
    domain::{AppSettings, Mode, ProviderConfig, ReplacementRule, VocabularyEntry},
    error::{EarError, EarResult},
};

const SETTINGS_FILE: &str = "settings.json";
const PROVIDERS_FILE: &str = "providers.json";
const VOCABULARY_FILE: &str = "vocabulary.json";
const REPLACEMENTS_FILE: &str = "replacements.json";
const PRICING_FILE: &str = "pricing.json";

pub struct JsonConfigStore {
    data_dir: PathBuf,
    operation_lock: Mutex<()>,
}

impl JsonConfigStore {
    /// Opens a portable data directory and creates only missing seed files.
    pub fn new(data_dir: impl Into<PathBuf>) -> EarResult<Self> {
        let data_dir = data_dir.into();
        fs::create_dir_all(data_dir.join("modes")).map_err(config_io_error)?;
        fs::create_dir_all(data_dir.join("audio")).map_err(config_io_error)?;
        fs::create_dir_all(data_dir.join("models/whisper")).map_err(config_io_error)?;
        fs::create_dir_all(data_dir.join("models/parakeet")).map_err(config_io_error)?;

        let store = Self {
            data_dir,
            operation_lock: Mutex::new(()),
        };
        store.seed_missing(SETTINGS_FILE, &AppSettings::default())?;
        store.seed_missing(PROVIDERS_FILE, &Vec::<ProviderConfig>::new())?;
        store.seed_missing(VOCABULARY_FILE, &Vec::<VocabularyEntry>::new())?;
        store.seed_missing(REPLACEMENTS_FILE, &Vec::<ReplacementRule>::new())?;
        store.seed_missing(PRICING_FILE, &default_pricing())?;
        for mode in starter_modes() {
            store.seed_missing(&format!("modes/{}.json", mode.id), &mode)?;
        }
        Ok(store)
    }

    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }

    pub fn load_pricing(&self) -> EarResult<serde_json::Value> {
        let _guard = self.lock()?;
        self.read_json(PRICING_FILE)
    }

    fn lock(&self) -> EarResult<MutexGuard<'_, ()>> {
        self.operation_lock
            .lock()
            .map_err(|_| EarError::Config("configuration store lock is poisoned".to_string()))
    }

    fn seed_missing<T: Serialize>(&self, relative_path: &str, value: &T) -> EarResult<()> {
        let path = self.data_dir.join(relative_path);
        match fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => Ok(()),
            Ok(_) => Err(EarError::Config(format!(
                "configuration path '{}' is not a file",
                path.display()
            ))),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                atomic_write_json(&path, value)
            }
            Err(error) => Err(EarError::Config(format!(
                "could not inspect '{}': {error}",
                path.display()
            ))),
        }
    }

    fn read_json<T: DeserializeOwned>(&self, relative_path: &str) -> EarResult<T> {
        let path = self.data_dir.join(relative_path);
        let bytes = fs::read(&path).map_err(|error| {
            EarError::Config(format!("could not read '{}': {error}", path.display()))
        })?;
        serde_json::from_slice(&bytes).map_err(|error| {
            EarError::Config(format!("invalid JSON in '{}': {error}", path.display()))
        })
    }

    fn write_json<T: Serialize + ?Sized>(&self, relative_path: &str, value: &T) -> EarResult<()> {
        atomic_write_json(&self.data_dir.join(relative_path), value)
    }

    fn mode_path(&self, mode_id: &str) -> EarResult<PathBuf> {
        validate_safe_id("mode", mode_id)?;
        Ok(self.data_dir.join("modes").join(format!("{mode_id}.json")))
    }
}

impl ConfigStore for JsonConfigStore {
    fn load_settings(&self) -> EarResult<AppSettings> {
        let _guard = self.lock()?;
        self.read_json(SETTINGS_FILE)
    }

    fn save_settings(&self, settings: &AppSettings) -> EarResult<()> {
        let _guard = self.lock()?;
        self.write_json(SETTINGS_FILE, settings)
    }

    fn load_pricing(&self) -> EarResult<serde_json::Value> {
        Self::load_pricing(self)
    }

    fn list_modes(&self) -> EarResult<Vec<Mode>> {
        let _guard = self.lock()?;
        let directory = self.data_dir.join("modes");
        let mut paths = fs::read_dir(&directory)
            .map_err(config_io_error)?
            .map(|entry| {
                let entry = entry.map_err(config_io_error)?;
                let file_type = entry.file_type().map_err(config_io_error)?;
                Ok((file_type.is_file()
                    && entry.path().extension().is_some_and(|ext| ext == "json"))
                .then(|| entry.path()))
            })
            .filter_map(|result| result.transpose())
            .collect::<EarResult<Vec<_>>>()?;
        paths.sort();

        let mut modes = paths
            .iter()
            .map(|path| {
                let relative = path
                    .strip_prefix(&self.data_dir)
                    .expect("mode paths remain under the data directory")
                    .to_string_lossy()
                    .replace('\\', "/");
                self.read_json::<Mode>(&relative)
            })
            .collect::<EarResult<Vec<_>>>()?;
        modes.sort_by(|left, right| {
            let left_order = STARTER_MODE_IDS
                .iter()
                .position(|id| *id == left.id)
                .unwrap_or(STARTER_MODE_IDS.len());
            let right_order = STARTER_MODE_IDS
                .iter()
                .position(|id| *id == right.id)
                .unwrap_or(STARTER_MODE_IDS.len());
            left_order
                .cmp(&right_order)
                .then_with(|| left.name.to_lowercase().cmp(&right.name.to_lowercase()))
                .then_with(|| left.id.cmp(&right.id))
        });
        Ok(modes)
    }

    fn save_mode(&self, mode: &Mode) -> EarResult<()> {
        let path = self.mode_path(&mode.id)?;
        let _guard = self.lock()?;
        atomic_write_json(&path, mode)
    }

    fn delete_mode(&self, mode_id: &str) -> EarResult<()> {
        let path = self.mode_path(mode_id)?;
        let _guard = self.lock()?;
        let relative = format!("modes/{mode_id}.json");
        let mode = self.read_json::<Mode>(&relative)?;
        if mode.built_in {
            return Err(EarError::Config(
                "built-in Modes can be edited but not deleted".to_string(),
            ));
        }
        fs::remove_file(path).map_err(config_io_error)
    }

    fn list_providers(&self) -> EarResult<Vec<ProviderConfig>> {
        let _guard = self.lock()?;
        let mut providers = self.read_json::<Vec<ProviderConfig>>(PROVIDERS_FILE)?;
        for provider in &mut providers {
            provider.has_api_key = false;
        }
        Ok(providers)
    }

    fn save_provider(&self, provider: &ProviderConfig) -> EarResult<()> {
        validate_safe_id("provider", &provider.id)?;
        let _guard = self.lock()?;
        let mut providers = self.read_json::<Vec<ProviderConfig>>(PROVIDERS_FILE)?;
        let mut persisted = provider.clone();
        persisted.has_api_key = false;
        if let Some(existing) = providers
            .iter_mut()
            .find(|existing| existing.id == provider.id)
        {
            *existing = persisted;
        } else {
            providers.push(persisted);
        }
        self.write_json(PROVIDERS_FILE, &providers)
    }

    fn load_vocabulary(&self) -> EarResult<Vec<VocabularyEntry>> {
        let _guard = self.lock()?;
        self.read_json(VOCABULARY_FILE)
    }

    fn save_vocabulary(&self, entries: &[VocabularyEntry]) -> EarResult<()> {
        let _guard = self.lock()?;
        self.write_json(VOCABULARY_FILE, entries)
    }

    fn load_replacements(&self) -> EarResult<Vec<ReplacementRule>> {
        let _guard = self.lock()?;
        self.read_json(REPLACEMENTS_FILE)
    }

    fn save_replacements(&self, rules: &[ReplacementRule]) -> EarResult<()> {
        let _guard = self.lock()?;
        self.write_json(REPLACEMENTS_FILE, rules)
    }
}

fn validate_safe_id(kind: &str, id: &str) -> EarResult<()> {
    let valid = !id.is_empty()
        && id.len() <= 128
        && id.bytes().all(|byte| {
            byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_'
        });
    if valid {
        Ok(())
    } else {
        Err(EarError::Config(format!(
            "{kind} ID must contain only lowercase ASCII letters, digits, '-' or '_'"
        )))
    }
}

fn atomic_write_json<T: Serialize + ?Sized>(path: &Path, value: &T) -> EarResult<()> {
    let parent = path.parent().ok_or_else(|| {
        EarError::Config(format!(
            "configuration path '{}' has no parent",
            path.display()
        ))
    })?;
    fs::create_dir_all(parent).map_err(config_io_error)?;

    let mut temporary = NamedTempFile::new_in(parent).map_err(config_io_error)?;
    serde_json::to_writer_pretty(&mut temporary, value)?;
    temporary.write_all(b"\n").map_err(config_io_error)?;
    temporary.as_file().sync_all().map_err(config_io_error)?;
    temporary.persist(path).map_err(|error| {
        EarError::Config(format!(
            "could not atomically replace '{}': {}",
            path.display(),
            error.error
        ))
    })?;
    Ok(())
}

fn config_io_error(error: io::Error) -> EarError {
    EarError::Config(error.to_string())
}

#[cfg(test)]
mod tests {
    use crate::domain::{HotkeyTriggerMode, ProviderCapability, ProviderKind};

    use super::*;

    #[test]
    fn first_launch_seeds_portable_files_and_second_launch_preserves_edits() {
        let directory = tempfile::TempDir::new().expect("temp directory");
        let data_dir = directory.path().join("portable/Ear");
        {
            let store = JsonConfigStore::new(&data_dir).expect("create config store");
            assert_eq!(store.data_dir(), data_dir);
            let modes = store.list_modes().expect("seeded Modes");
            let ids = modes
                .iter()
                .map(|mode| mode.id.as_str())
                .collect::<Vec<_>>();
            assert_eq!(ids, STARTER_MODE_IDS);
            assert!(modes.iter().all(|mode| mode.built_in));
            assert!(modes[0].llm_model.is_none());
            assert!(modes[1].context.use_active_app);
            assert!(!modes[2].context.use_selected_text);
            assert!(modes[4].context.use_selected_text);

            let pricing = store.load_pricing().expect("default pricing");
            assert_eq!(pricing["version"], 1);
            assert_eq!(pricing["sttPerMinuteUsd"]["local-whisper"], 0.0);
            assert!(
                pricing["llmPerMillionTokensUsd"]["gpt-4.1-mini"]["input"]
                    .as_f64()
                    .expect("priced model")
                    > 0.0
            );

            let mut settings = store.load_settings().expect("default settings");
            settings.hotkeys.trigger_mode = HotkeyTriggerMode::Toggle;
            settings.sound_cue_volume = 0.25;
            store.save_settings(&settings).expect("edit settings");
            let mut message = modes[1].clone();
            message.system_prompt = "Preserve this user edit.".to_string();
            store.save_mode(&message).expect("edit built-in Mode");
        }

        let reopened = JsonConfigStore::new(&data_dir).expect("reopen config store");
        let settings = reopened.load_settings().expect("reload settings");
        assert_eq!(settings.hotkeys.trigger_mode, HotkeyTriggerMode::Toggle);
        assert_eq!(settings.sound_cue_volume, 0.25);
        let modes = reopened.list_modes().expect("reload Modes");
        assert_eq!(modes.len(), 5);
        assert_eq!(modes[1].system_prompt, "Preserve this user edit.");
        for file in [
            "settings.json",
            "providers.json",
            "vocabulary.json",
            "replacements.json",
            "pricing.json",
        ] {
            assert!(data_dir.join(file).is_file(), "missing {file}");
        }
        for mode_id in STARTER_MODE_IDS {
            assert!(data_dir
                .join("modes")
                .join(format!("{mode_id}.json"))
                .is_file());
        }
    }

    #[test]
    fn all_config_round_trips_and_custom_mode_deletion_work() {
        let directory = tempfile::TempDir::new().expect("temp directory");
        let store = JsonConfigStore::new(directory.path()).expect("config store");

        let provider = ProviderConfig {
            id: "openai".to_string(),
            display_name: "OpenAI".to_string(),
            kind: ProviderKind::Openai,
            capabilities: vec![ProviderCapability::Stt, ProviderCapability::Llm],
            base_url: Some("https://api.openai.com/v1".to_string()),
            default_model: Some("gpt-4.1-mini".to_string()),
            requires_api_key: true,
            has_api_key: true,
        };
        store.save_provider(&provider).expect("save provider");
        let loaded_provider = store.list_providers().expect("list providers");
        assert_eq!(loaded_provider.len(), 1);
        assert!(!loaded_provider[0].has_api_key);
        let raw_providers =
            fs::read_to_string(directory.path().join(PROVIDERS_FILE)).expect("read provider JSON");
        assert!(!raw_providers.contains("\"hasApiKey\": true"));
        assert!(!raw_providers.contains("apiKey"));

        let vocabulary = vec![VocabularyEntry {
            id: "term-1".to_string(),
            term: "Parakeet".to_string(),
            note: Some("NVIDIA ASR".to_string()),
        }];
        store.save_vocabulary(&vocabulary).expect("save vocabulary");
        let loaded_vocabulary = store.load_vocabulary().expect("load vocabulary");
        assert_eq!(loaded_vocabulary[0].term, "Parakeet");

        let replacements = vec![ReplacementRule {
            id: "rule-1".to_string(),
            pattern: "ear".to_string(),
            replacement: "Ear".to_string(),
            is_regex: false,
            case_sensitive: false,
            whole_word: true,
            enabled: true,
        }];
        store
            .save_replacements(&replacements)
            .expect("save replacements");
        assert_eq!(
            store.load_replacements().expect("load replacements")[0].replacement,
            "Ear"
        );

        let mut custom = store.list_modes().expect("Modes")[0].clone();
        custom.id = "custom-mode".to_string();
        custom.name = "Custom Mode".to_string();
        custom.built_in = false;
        store.save_mode(&custom).expect("save custom Mode");
        assert_eq!(store.list_modes().expect("list custom Mode").len(), 6);
        store.delete_mode(&custom.id).expect("delete custom Mode");
        assert_eq!(store.list_modes().expect("list after delete").len(), 5);
    }

    #[test]
    fn atomic_replacement_leaves_valid_json_and_no_temp_files() {
        let directory = tempfile::TempDir::new().expect("temp directory");
        let store = JsonConfigStore::new(directory.path()).expect("config store");
        for volume in [0.1, 0.8, 0.4] {
            let mut settings = store.load_settings().expect("load settings");
            settings.sound_cue_volume = volume;
            store
                .save_settings(&settings)
                .expect("atomically replace settings");
            let reparsed: AppSettings = serde_json::from_slice(
                &fs::read(directory.path().join(SETTINGS_FILE)).expect("read settings"),
            )
            .expect("valid settings JSON");
            assert_eq!(reparsed.sound_cue_volume, volume);
        }
        let residue = fs::read_dir(directory.path())
            .expect("list data directory")
            .filter_map(Result::ok)
            .any(|entry| entry.file_name().to_string_lossy().starts_with(".tmp"));
        assert!(!residue, "atomic writes must clean up temporary files");
    }

    #[test]
    fn unsafe_ids_built_in_deletion_and_malformed_json_are_rejected() {
        let directory = tempfile::TempDir::new().expect("temp directory");
        let store = JsonConfigStore::new(directory.path()).expect("config store");
        let mut invalid = store.list_modes().expect("Modes")[0].clone();
        invalid.id = "../escape".to_string();
        invalid.built_in = false;
        assert!(store.save_mode(&invalid).is_err());
        assert!(!directory
            .path()
            .parent()
            .expect("parent")
            .join("escape.json")
            .exists());
        assert!(store.delete_mode("raw-voice").is_err());

        fs::write(directory.path().join(SETTINGS_FILE), b"{ not valid json")
            .expect("write malformed fixture");
        assert!(store.load_settings().is_err());
    }
}
