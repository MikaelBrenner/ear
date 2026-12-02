use std::{
    collections::BTreeSet,
    fs, io,
    path::Path,
    sync::{Mutex, MutexGuard},
};

use chrono::{DateTime, Duration, SecondsFormat, Utc};
use rusqlite::{
    params, params_from_iter,
    types::{Type, Value},
    Connection, OptionalExtension, Row,
};

use super::HistoryStore;
use crate::{
    domain::{
        DictationMetrics, DictationRecord, DictationStatus, HistoryQuery, RetentionConfig,
        UsageSummary,
    },
    error::{EarError, EarResult},
};

const SCHEMA_VERSION: u32 = 1;
const MAX_HISTORY_LIMIT: usize = 500;
const SELECT_COLUMNS: &str = "\
    dictations.id, dictations.created_at, dictations.status, dictations.mode_id, \
    dictations.mode_name, dictations.stt_provider, dictations.stt_model, \
    dictations.llm_provider, dictations.llm_model, dictations.active_app_name, \
    dictations.active_app_id, dictations.selected_text, dictations.raw_transcript, \
    dictations.final_text, dictations.error_message, dictations.audio_path, \
    dictations.audio_duration_ms, dictations.stt_latency_ms, dictations.llm_latency_ms, \
    dictations.total_latency_ms, dictations.input_tokens, dictations.output_tokens, \
    dictations.estimated_cost_usd";

const MIGRATION_V1: &str = r#"
CREATE TABLE IF NOT EXISTS dictations (
  id TEXT PRIMARY KEY,
  created_at TEXT NOT NULL,
  status TEXT NOT NULL,
  mode_id TEXT NOT NULL,
  mode_name TEXT NOT NULL,
  stt_provider TEXT NOT NULL,
  stt_model TEXT NOT NULL,
  llm_provider TEXT,
  llm_model TEXT,
  active_app_name TEXT,
  active_app_id TEXT,
  selected_text TEXT,
  raw_transcript TEXT,
  final_text TEXT,
  error_message TEXT,
  audio_path TEXT,
  audio_duration_ms INTEGER NOT NULL DEFAULT 0,
  stt_latency_ms INTEGER NOT NULL DEFAULT 0,
  llm_latency_ms INTEGER NOT NULL DEFAULT 0,
  total_latency_ms INTEGER NOT NULL DEFAULT 0,
  input_tokens INTEGER,
  output_tokens INTEGER,
  estimated_cost_usd REAL
);

CREATE INDEX IF NOT EXISTS dictations_created_at_idx ON dictations(created_at DESC);
CREATE INDEX IF NOT EXISTS dictations_mode_id_idx ON dictations(mode_id);
CREATE INDEX IF NOT EXISTS dictations_status_idx ON dictations(status);

CREATE VIRTUAL TABLE IF NOT EXISTS dictations_fts USING fts5(
  raw_transcript,
  final_text,
  mode_name,
  active_app_name,
  content='dictations',
  content_rowid='rowid'
);

CREATE TRIGGER IF NOT EXISTS dictations_ai AFTER INSERT ON dictations BEGIN
  INSERT INTO dictations_fts(rowid, raw_transcript, final_text, mode_name, active_app_name)
  VALUES (new.rowid, new.raw_transcript, new.final_text, new.mode_name, new.active_app_name);
END;

CREATE TRIGGER IF NOT EXISTS dictations_ad AFTER DELETE ON dictations BEGIN
  INSERT INTO dictations_fts(dictations_fts, rowid, raw_transcript, final_text, mode_name, active_app_name)
  VALUES ('delete', old.rowid, old.raw_transcript, old.final_text, old.mode_name, old.active_app_name);
END;

CREATE TRIGGER IF NOT EXISTS dictations_au AFTER UPDATE ON dictations BEGIN
  INSERT INTO dictations_fts(dictations_fts, rowid, raw_transcript, final_text, mode_name, active_app_name)
  VALUES ('delete', old.rowid, old.raw_transcript, old.final_text, old.mode_name, old.active_app_name);
  INSERT INTO dictations_fts(rowid, raw_transcript, final_text, mode_name, active_app_name)
  VALUES (new.rowid, new.raw_transcript, new.final_text, new.mode_name, new.active_app_name);
END;
"#;

pub struct SqliteHistoryStore {
    connection: Mutex<Connection>,
}

impl SqliteHistoryStore {
    pub fn open(path: impl AsRef<Path>) -> EarResult<Self> {
        let path = path.as_ref();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(config_io_error)?;
        }
        Self::from_connection(Connection::open(path)?)
    }

    fn from_connection(connection: Connection) -> EarResult<Self> {
        connection.execute_batch("PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;")?;
        let mut store = Self {
            connection: Mutex::new(connection),
        };
        store.migrate()?;
        Ok(store)
    }

    fn migrate(&mut self) -> EarResult<()> {
        let connection = self
            .connection
            .get_mut()
            .map_err(|_| EarError::Storage("history database lock is poisoned".to_string()))?;
        let version =
            connection.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))?;
        if version > SCHEMA_VERSION {
            return Err(EarError::Storage(format!(
                "history schema version {version} is newer than supported version {SCHEMA_VERSION}"
            )));
        }
        if version < SCHEMA_VERSION {
            let transaction = connection.transaction()?;
            transaction.execute_batch(MIGRATION_V1)?;
            transaction.pragma_update(None, "user_version", SCHEMA_VERSION)?;
            transaction.commit()?;
        }
        Ok(())
    }

    fn connection(&self) -> EarResult<MutexGuard<'_, Connection>> {
        self.connection
            .lock()
            .map_err(|_| EarError::Storage("history database lock is poisoned".to_string()))
    }

    fn write_record(&self, record: &DictationRecord, insert: bool) -> EarResult<()> {
        let connection = self.connection()?;
        let statement = if insert {
            r#"INSERT INTO dictations (
                id, created_at, status, mode_id, mode_name, stt_provider, stt_model,
                llm_provider, llm_model, active_app_name, active_app_id, selected_text,
                raw_transcript, final_text, error_message, audio_path, audio_duration_ms,
                stt_latency_ms, llm_latency_ms, total_latency_ms, input_tokens,
                output_tokens, estimated_cost_usd
            ) VALUES (
                ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14,
                ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23
            )"#
        } else {
            r#"UPDATE dictations SET
                created_at = ?2, status = ?3, mode_id = ?4, mode_name = ?5,
                stt_provider = ?6, stt_model = ?7, llm_provider = ?8, llm_model = ?9,
                active_app_name = ?10, active_app_id = ?11, selected_text = ?12,
                raw_transcript = ?13, final_text = ?14, error_message = ?15,
                audio_path = ?16, audio_duration_ms = ?17, stt_latency_ms = ?18,
                llm_latency_ms = ?19, total_latency_ms = ?20, input_tokens = ?21,
                output_tokens = ?22, estimated_cost_usd = ?23
            WHERE id = ?1"#
        };
        let changed = connection.execute(
            statement,
            params![
                record.id,
                record.created_at,
                status_as_str(record.status),
                record.mode_id,
                record.mode_name,
                record.stt_provider,
                record.stt_model,
                record.llm_provider,
                record.llm_model,
                record.active_app_name,
                record.active_app_id,
                record.selected_text,
                record.raw_transcript,
                record.final_text,
                record.error_message,
                record.audio_path,
                checked_i64(record.metrics.audio_duration_ms)?,
                checked_i64(record.metrics.stt_latency_ms)?,
                checked_i64(record.metrics.llm_latency_ms)?,
                checked_i64(record.metrics.total_latency_ms)?,
                checked_optional_i64(record.metrics.input_tokens)?,
                checked_optional_i64(record.metrics.output_tokens)?,
                record.metrics.estimated_cost_usd,
            ],
        )?;
        if !insert && changed == 0 {
            return Err(EarError::Storage(format!(
                "dictation '{}' does not exist",
                record.id
            )));
        }
        Ok(())
    }

    #[cfg(test)]
    fn open_in_memory() -> EarResult<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }
}

impl HistoryStore for SqliteHistoryStore {
    fn insert(&self, record: &DictationRecord) -> EarResult<()> {
        self.write_record(record, true)
    }

    fn update(&self, record: &DictationRecord) -> EarResult<()> {
        self.write_record(record, false)
    }

    fn get_by_id(&self, id: &str) -> EarResult<Option<DictationRecord>> {
        let connection = self.connection()?;
        let sql = format!("SELECT {SELECT_COLUMNS} FROM dictations WHERE dictations.id = ?1");
        connection
            .query_row(&sql, params![id], record_from_row)
            .optional()
            .map_err(Into::into)
    }

    fn search(&self, query: &HistoryQuery) -> EarResult<Vec<DictationRecord>> {
        let connection = self.connection()?;
        let mut sql = format!("SELECT {SELECT_COLUMNS} FROM dictations");
        let mut conditions = Vec::new();
        let mut values = Vec::new();

        if let Some(fts_query) = query.query.as_deref().and_then(fts_prefix_query) {
            sql.push_str(" JOIN dictations_fts ON dictations_fts.rowid = dictations.rowid");
            values.push(Value::Text(fts_query));
            conditions.push(format!("dictations_fts MATCH ?{}", values.len()));
        }
        if let Some(mode_id) = query.mode_id.as_deref().filter(|value| !value.is_empty()) {
            values.push(Value::Text(mode_id.to_string()));
            conditions.push(format!("dictations.mode_id = ?{}", values.len()));
        }
        if let Some(status) = query.status {
            values.push(Value::Text(status_as_str(status).to_string()));
            conditions.push(format!("dictations.status = ?{}", values.len()));
        }
        if !conditions.is_empty() {
            sql.push_str(" WHERE ");
            sql.push_str(&conditions.join(" AND "));
        }
        sql.push_str(" ORDER BY julianday(dictations.created_at) DESC, dictations.rowid DESC");
        values.push(Value::Integer(
            query.limit.clamp(1, MAX_HISTORY_LIMIT) as i64
        ));
        sql.push_str(&format!(" LIMIT ?{}", values.len()));
        values.push(Value::Integer(query.offset.min(i64::MAX as usize) as i64));
        sql.push_str(&format!(" OFFSET ?{}", values.len()));

        let mut statement = connection.prepare(&sql)?;
        let records = statement
            .query_map(params_from_iter(values.iter()), record_from_row)?
            .collect::<Result<Vec<_>, _>>()?;
        Ok(records)
    }

    fn delete(&self, id: &str) -> EarResult<bool> {
        let connection = self.connection()?;
        Ok(connection.execute("DELETE FROM dictations WHERE id = ?1", params![id])? > 0)
    }

    fn clear(&self) -> EarResult<u64> {
        let connection = self.connection()?;
        Ok(connection.execute("DELETE FROM dictations", [])? as u64)
    }

    fn usage_summary(&self) -> EarResult<UsageSummary> {
        let connection = self.connection()?;
        connection
            .query_row(
                r#"SELECT
                    COUNT(*),
                    COALESCE(SUM(CASE WHEN status = 'completed' THEN 1 ELSE 0 END), 0),
                    COALESCE(SUM(CASE WHEN status = 'failed' THEN 1 ELSE 0 END), 0),
                    COALESCE(AVG(stt_latency_ms), 0.0),
                    COALESCE(AVG(llm_latency_ms), 0.0),
                    COALESCE(SUM(input_tokens), 0),
                    COALESCE(SUM(output_tokens), 0),
                    COALESCE(SUM(estimated_cost_usd), 0.0)
                FROM dictations"#,
                [],
                |row| {
                    Ok(UsageSummary {
                        total_dictations: row.get(0)?,
                        completed_dictations: row.get(1)?,
                        failed_dictations: row.get(2)?,
                        average_stt_latency_ms: row.get(3)?,
                        average_llm_latency_ms: row.get(4)?,
                        total_input_tokens: row.get(5)?,
                        total_output_tokens: row.get(6)?,
                        estimated_cost_usd: row.get(7)?,
                    })
                },
            )
            .map_err(Into::into)
    }

    fn purge_retention(&self, retention: &RetentionConfig, now: DateTime<Utc>) -> EarResult<u64> {
        Ok(self.purge_retention_audio_paths(retention, now)?.len() as u64)
    }

    fn purge_retention_audio_paths(
        &self,
        retention: &RetentionConfig,
        now: DateTime<Utc>,
    ) -> EarResult<Vec<Option<String>>> {
        if retention.retention_days.is_none() && retention.max_entries.is_none() {
            return Ok(Vec::new());
        }

        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let mut ids = BTreeSet::new();

        if let Some(days) = retention.retention_days {
            let cutoff = (now - Duration::days(i64::from(days)))
                .to_rfc3339_opts(SecondsFormat::Millis, true);
            let mut statement = transaction
                .prepare("SELECT id FROM dictations WHERE julianday(created_at) < julianday(?1)")?;
            let expired = statement
                .query_map(params![cutoff], |row| row.get::<_, String>(0))?
                .collect::<Result<Vec<_>, _>>()?;
            ids.extend(expired);
        }

        if let Some(max_entries) = retention.max_entries {
            let mut statement = transaction.prepare(
                "SELECT id FROM dictations ORDER BY julianday(created_at) DESC, rowid DESC LIMIT -1 OFFSET ?1",
            )?;
            let overflow = statement
                .query_map(params![i64::from(max_entries)], |row| {
                    row.get::<_, String>(0)
                })?
                .collect::<Result<Vec<_>, _>>()?;
            ids.extend(overflow);
        }

        let mut removed_audio_paths = Vec::with_capacity(ids.len());
        for id in ids {
            let audio_path = transaction
                .query_row(
                    "SELECT audio_path FROM dictations WHERE id = ?1",
                    params![id],
                    |row| row.get::<_, Option<String>>(0),
                )
                .optional()?
                .flatten();
            let deleted =
                transaction.execute("DELETE FROM dictations WHERE id = ?1", params![id])?;
            if deleted > 0 {
                removed_audio_paths.push(audio_path);
            }
        }
        transaction.commit()?;
        Ok(removed_audio_paths)
    }

    fn clear_audio_paths(&self) -> EarResult<Vec<String>> {
        let mut connection = self.connection()?;
        let transaction = connection.transaction()?;
        let paths = {
            let mut statement = transaction
                .prepare("SELECT audio_path FROM dictations WHERE audio_path IS NOT NULL")?;
            let rows = statement.query_map([], |row| row.get::<_, String>(0))?;
            rows.collect::<Result<Vec<_>, _>>()?
        };
        transaction.execute(
            "UPDATE dictations SET audio_path = NULL WHERE audio_path IS NOT NULL",
            [],
        )?;
        transaction.commit()?;
        Ok(paths)
    }
}

fn config_io_error(error: io::Error) -> EarError {
    EarError::Config(error.to_string())
}

fn checked_i64(value: u64) -> EarResult<i64> {
    i64::try_from(value)
        .map_err(|_| EarError::Storage("history metric exceeds SQLite's integer range".to_string()))
}

fn checked_optional_i64(value: Option<u64>) -> EarResult<Option<i64>> {
    value.map(checked_i64).transpose()
}

fn status_as_str(status: DictationStatus) -> &'static str {
    match status {
        DictationStatus::Pending => "pending",
        DictationStatus::Completed => "completed",
        DictationStatus::Failed => "failed",
    }
}

fn parse_status(value: &str) -> Result<DictationStatus, rusqlite::Error> {
    match value {
        "pending" => Ok(DictationStatus::Pending),
        "completed" => Ok(DictationStatus::Completed),
        "failed" => Ok(DictationStatus::Failed),
        _ => Err(rusqlite::Error::FromSqlConversionFailure(
            2,
            Type::Text,
            Box::new(io::Error::new(
                io::ErrorKind::InvalidData,
                format!("unknown dictation status '{value}'"),
            )),
        )),
    }
}

fn record_from_row(row: &Row<'_>) -> rusqlite::Result<DictationRecord> {
    let status: String = row.get(2)?;
    Ok(DictationRecord {
        id: row.get(0)?,
        created_at: row.get(1)?,
        status: parse_status(&status)?,
        mode_id: row.get(3)?,
        mode_name: row.get(4)?,
        stt_provider: row.get(5)?,
        stt_model: row.get(6)?,
        llm_provider: row.get(7)?,
        llm_model: row.get(8)?,
        active_app_name: row.get(9)?,
        active_app_id: row.get(10)?,
        selected_text: row.get(11)?,
        raw_transcript: row.get(12)?,
        final_text: row.get(13)?,
        error_message: row.get(14)?,
        audio_path: row.get(15)?,
        metrics: DictationMetrics {
            audio_duration_ms: row.get(16)?,
            stt_latency_ms: row.get(17)?,
            llm_latency_ms: row.get(18)?,
            total_latency_ms: row.get(19)?,
            input_tokens: row.get(20)?,
            output_tokens: row.get(21)?,
            estimated_cost_usd: row.get(22)?,
        },
    })
}

/// Treat search input as literal terms rather than executable FTS5 syntax.
fn fts_prefix_query(query: &str) -> Option<String> {
    let terms = query
        .split_whitespace()
        .map(|term| format!("\"{}\"*", term.replace('"', "\"\"")))
        .collect::<Vec<_>>();
    (!terms.is_empty()).then(|| terms.join(" "))
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;
    use tempfile::TempDir;

    use super::*;

    fn record(id: &str, created_at: DateTime<Utc>, status: DictationStatus) -> DictationRecord {
        DictationRecord {
            id: id.to_string(),
            created_at: created_at.to_rfc3339_opts(SecondsFormat::Millis, true),
            status,
            mode_id: "message".to_string(),
            mode_name: "Message".to_string(),
            stt_provider: "local-whisper".to_string(),
            stt_model: "whisper-base".to_string(),
            llm_provider: None,
            llm_model: None,
            active_app_name: Some("Test Editor".to_string()),
            active_app_id: Some("editor".to_string()),
            selected_text: None,
            raw_transcript: Some("initial raw words".to_string()),
            final_text: Some("initial final words".to_string()),
            error_message: None,
            audio_path: Some(format!("audio/{id}.wav")),
            metrics: DictationMetrics {
                audio_duration_ms: 2_000,
                stt_latency_ms: 100,
                llm_latency_ms: 50,
                total_latency_ms: 160,
                input_tokens: Some(10),
                output_tokens: Some(20),
                estimated_cost_usd: Some(0.01),
            },
        }
    }

    fn at(day: u32, hour: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 12, day, hour, 0, 0)
            .single()
            .expect("valid test timestamp")
    }

    #[test]
    fn migration_crud_and_fts_sync_survive_reopen() {
        let directory = TempDir::new().expect("temp directory");
        let path = directory.path().join("nested/history.sqlite");
        {
            let store = SqliteHistoryStore::open(&path).expect("open history");
            let mut item = record("one", at(1, 10), DictationStatus::Pending);
            store.insert(&item).expect("insert record");
            assert_eq!(
                store
                    .get_by_id("one")
                    .expect("get inserted record")
                    .expect("record exists")
                    .status,
                DictationStatus::Pending
            );

            item.status = DictationStatus::Completed;
            item.raw_transcript = Some("replacement raw transcript".to_string());
            item.final_text = Some("polished searchable output".to_string());
            store.update(&item).expect("update record");
            assert!(
                store
                    .search(&HistoryQuery {
                        query: Some("initial".to_string()),
                        ..HistoryQuery::default()
                    })
                    .expect("search stale text")
                    .is_empty(),
                "update trigger must remove stale FTS text"
            );
            assert_eq!(
                store
                    .search(&HistoryQuery {
                        query: Some("polished".to_string()),
                        ..HistoryQuery::default()
                    })
                    .expect("search updated text")
                    .len(),
                1
            );
        }

        let reopened = SqliteHistoryStore::open(&path).expect("idempotent migration on reopen");
        let version = reopened
            .connection()
            .expect("connection")
            .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
            .expect("schema version");
        assert_eq!(version, SCHEMA_VERSION);
        assert_eq!(
            reopened
                .search(&HistoryQuery {
                    query: Some("searchable".to_string()),
                    ..HistoryQuery::default()
                })
                .expect("FTS survives reopen")
                .len(),
            1
        );
        assert!(reopened.delete("one").expect("delete record"));
        assert!(!reopened.delete("one").expect("idempotent delete result"));
        assert!(reopened.get_by_id("one").expect("get deleted").is_none());
    }

    #[test]
    fn search_escapes_fts_syntax_and_filters_with_pagination() {
        let store = SqliteHistoryStore::open_in_memory().expect("memory history");
        let mut first = record("first", at(1, 9), DictationStatus::Completed);
        first.raw_transcript = Some("C++ notes for Ear's parser".to_string());
        first.final_text = Some("Release checklist".to_string());
        store.insert(&first).expect("insert first");

        let mut second = record("second", at(1, 10), DictationStatus::Completed);
        second.raw_transcript = Some("C++ second note".to_string());
        store.insert(&second).expect("insert second");

        let mut third = record("third", at(1, 11), DictationStatus::Failed);
        third.mode_id = "email".to_string();
        third.mode_name = "Email".to_string();
        third.raw_transcript = Some("C++ failure note".to_string());
        store.insert(&third).expect("insert third");

        let page = store
            .search(&HistoryQuery {
                query: Some("C++".to_string()),
                mode_id: Some("message".to_string()),
                status: Some(DictationStatus::Completed),
                limit: 1,
                offset: 1,
            })
            .expect("filtered page");
        assert_eq!(page.len(), 1);
        assert_eq!(page[0].id, "first");

        let literal_syntax = store
            .search(&HistoryQuery {
                query: Some("\" unfinished [bracket]".to_string()),
                ..HistoryQuery::default()
            })
            .expect("special characters are not FTS syntax errors");
        assert!(literal_syntax.is_empty());
        assert_eq!(
            store
                .search(&HistoryQuery {
                    query: Some("   ".to_string()),
                    limit: 5000,
                    ..HistoryQuery::default()
                })
                .expect("blank query lists records")
                .len(),
            3
        );
    }

    #[test]
    fn usage_aggregation_and_clear_count_all_records() {
        let store = SqliteHistoryStore::open_in_memory().expect("memory history");
        store
            .insert(&record("one", at(1, 9), DictationStatus::Completed))
            .expect("insert one");
        let mut two = record("two", at(1, 10), DictationStatus::Failed);
        two.metrics.stt_latency_ms = 300;
        two.metrics.llm_latency_ms = 150;
        two.metrics.input_tokens = None;
        two.metrics.output_tokens = Some(30);
        two.metrics.estimated_cost_usd = None;
        store.insert(&two).expect("insert two");
        store
            .insert(&record("three", at(1, 11), DictationStatus::Pending))
            .expect("insert three");

        let summary = store.usage_summary().expect("usage summary");
        assert_eq!(summary.total_dictations, 3);
        assert_eq!(summary.completed_dictations, 1);
        assert_eq!(summary.failed_dictations, 1);
        assert_eq!(summary.average_stt_latency_ms, 500.0 / 3.0);
        assert_eq!(summary.average_llm_latency_ms, 250.0 / 3.0);
        assert_eq!(summary.total_input_tokens, 20);
        assert_eq!(summary.total_output_tokens, 70);
        assert!((summary.estimated_cost_usd - 0.02).abs() < f64::EPSILON);
        assert_eq!(store.clear().expect("clear history"), 3);
        assert_eq!(
            store
                .usage_summary()
                .expect("empty summary")
                .total_dictations,
            0
        );
    }

    #[test]
    fn retention_purges_by_age_then_max_count() {
        let store = SqliteHistoryStore::open_in_memory().expect("memory history");
        store
            .insert(&record("old", at(1, 8), DictationStatus::Completed))
            .expect("insert old");
        store
            .insert(&record("recent", at(1, 10), DictationStatus::Completed))
            .expect("insert recent");
        store
            .insert(&record("newest", at(1, 11), DictationStatus::Completed))
            .expect("insert newest");

        let age_deleted = store
            .purge_retention(
                &RetentionConfig {
                    retention_days: Some(1),
                    max_entries: None,
                    ..RetentionConfig::default()
                },
                at(2, 9),
            )
            .expect("age purge");
        assert_eq!(age_deleted, 1);
        assert!(store.get_by_id("old").expect("old purged").is_none());

        let count_deleted = store
            .purge_retention(
                &RetentionConfig {
                    retention_days: None,
                    max_entries: Some(1),
                    ..RetentionConfig::default()
                },
                at(2, 9),
            )
            .expect("count purge");
        assert_eq!(count_deleted, 1);
        assert!(store
            .get_by_id("recent")
            .expect("overflow purged")
            .is_none());
        assert!(store
            .get_by_id("newest")
            .expect("newest retained")
            .is_some());
    }

    #[test]
    fn retention_returns_removed_audio_paths_and_clear_audio_paths_nulls_only_audio() {
        let store = SqliteHistoryStore::open_in_memory().expect("memory history");
        let mut old = record("old", at(1, 8), DictationStatus::Completed);
        old.audio_path = Some("D:/tmp/old.wav".to_string());
        let mut recent = record("recent", at(1, 10), DictationStatus::Completed);
        recent.audio_path = Some("D:/tmp/recent.wav".to_string());
        store.insert(&old).expect("insert old");
        store.insert(&recent).expect("insert recent");

        let removed = store
            .purge_retention_audio_paths(
                &RetentionConfig {
                    retention_days: Some(1),
                    max_entries: None,
                    ..RetentionConfig::default()
                },
                at(2, 9),
            )
            .expect("retention paths");
        assert_eq!(removed, vec![Some("D:/tmp/old.wav".to_string())]);

        let cleared_paths = store.clear_audio_paths().expect("clear audio paths");
        assert_eq!(cleared_paths, vec!["D:/tmp/recent.wav".to_string()]);
        let kept = store
            .get_by_id("recent")
            .expect("load recent")
            .expect("recent stays in sqlite");
        assert!(kept.audio_path.is_none());
    }
}
