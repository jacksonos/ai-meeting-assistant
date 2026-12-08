//! Local SQLite persistence for settings, opt-in session history, and user knowledge (ADR-020).

use std::path::Path;
use std::sync::Mutex;

use copilot_contracts::{
    ModelProfile, SuggestionDepth, SuggestionStyle, TranscriptSegment, TranscriptionLanguageMode,
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

pub mod updates;

#[derive(Debug, thiserror::Error)]
pub enum StorageError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("serialization error: {0}")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppSettings {
    pub capture_excluded: bool,
    pub communications_mode: bool,
    /// Opt-in only: false by default (ADR-010, security-privacy.md).
    pub history_enabled: bool,
    pub language: TranscriptionLanguageMode,
    pub vocabulary_prompt: String,
    pub suggestion_style: SuggestionStyle,
    pub suggestion_depth: SuggestionDepth,
    pub model_profile: ModelProfile,
    pub gateway_url: String,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            capture_excluded: true,
            communications_mode: false,
            history_enabled: false,
            language: TranscriptionLanguageMode::Auto,
            vocabulary_prompt: String::new(),
            suggestion_style: SuggestionStyle::Technical,
            suggestion_depth: SuggestionDepth::Medium,
            model_profile: ModelProfile::UltraFast,
            gateway_url: "http://127.0.0.1:8080".to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistorySessionSummary {
    pub id: String,
    pub started_at: u64,
    pub ended_at: u64,
    pub segment_count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalKnowledgeItem {
    pub id: String,
    pub category: String,
    pub content: String,
    pub updated_at: u64,
}

pub struct Storage {
    conn: Mutex<Connection>,
}

impl Storage {
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        if let Some(parent) = path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let conn = Connection::open(path)?;
        Self::from_connection(conn)
    }

    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        Self::from_connection(conn)
    }

    fn from_connection(conn: Connection) -> Result<Self, StorageError> {
        conn.execute_batch(
            "
            PRAGMA journal_mode = WAL;
            PRAGMA foreign_keys = ON;

            CREATE TABLE IF NOT EXISTS settings (
                id INTEGER PRIMARY KEY CHECK (id = 1),
                json TEXT NOT NULL
            );

            CREATE TABLE IF NOT EXISTS history_sessions (
                id TEXT PRIMARY KEY,
                started_at INTEGER NOT NULL,
                ended_at INTEGER NOT NULL
            );

            CREATE TABLE IF NOT EXISTS history_segments (
                id TEXT NOT NULL,
                session_id TEXT NOT NULL,
                json TEXT NOT NULL,
                timestamp INTEGER NOT NULL,
                PRIMARY KEY (session_id, id),
                FOREIGN KEY (session_id) REFERENCES history_sessions(id) ON DELETE CASCADE
            );

            CREATE TABLE IF NOT EXISTS user_knowledge (
                id TEXT PRIMARY KEY,
                category TEXT NOT NULL,
                content TEXT NOT NULL,
                updated_at INTEGER NOT NULL
            );
            ",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn load_settings(&self) -> Result<AppSettings, StorageError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let raw: Option<String> = conn
            .query_row("SELECT json FROM settings WHERE id = 1", [], |row| {
                row.get(0)
            })
            .optional()?;
        match raw {
            Some(json) => Ok(serde_json::from_str(&json)?),
            None => Ok(AppSettings::default()),
        }
    }

    pub fn save_settings(&self, settings: &AppSettings) -> Result<(), StorageError> {
        let json = serde_json::to_string(settings)?;
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO settings (id, json) VALUES (1, ?1)
             ON CONFLICT(id) DO UPDATE SET json = excluded.json",
            params![json],
        )?;
        Ok(())
    }

    /// Persists a finished session ONLY when `settings.history_enabled` is `true`.
    /// Returns `Ok(false)` and writes nothing when disabled (privacy by default).
    pub fn save_history_session(
        &self,
        id: &str,
        started_at: u64,
        ended_at: u64,
        segments: &[TranscriptSegment],
    ) -> Result<bool, StorageError> {
        if !self.load_settings()?.history_enabled {
            return Ok(false);
        }
        let mut conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction()?;
        tx.execute(
            "INSERT INTO history_sessions (id, started_at, ended_at) VALUES (?1, ?2, ?3)
             ON CONFLICT(id) DO UPDATE SET started_at = excluded.started_at, ended_at = excluded.ended_at",
            params![id, started_at as i64, ended_at as i64],
        )?;
        for seg in segments {
            let json = serde_json::to_string(seg)?;
            tx.execute(
                "INSERT INTO history_segments (id, session_id, json, timestamp)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(session_id, id) DO UPDATE SET json = excluded.json, timestamp = excluded.timestamp",
                params![&*seg.id, id, json, seg.timestamp as i64],
            )?;
        }
        tx.commit()?;
        Ok(true)
    }

    pub fn list_history_sessions(&self) -> Result<Vec<HistorySessionSummary>, StorageError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT s.id, s.started_at, s.ended_at, COUNT(seg.id)
             FROM history_sessions s
             LEFT JOIN history_segments seg ON seg.session_id = s.id
             GROUP BY s.id
             ORDER BY s.started_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(HistorySessionSummary {
                id: row.get(0)?,
                started_at: row.get::<_, i64>(1)? as u64,
                ended_at: row.get::<_, i64>(2)? as u64,
                segment_count: row.get::<_, i64>(3)? as usize,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn get_history_segments(
        &self,
        session_id: &str,
    ) -> Result<Vec<TranscriptSegment>, StorageError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT json FROM history_segments WHERE session_id = ?1 ORDER BY timestamp ASC",
        )?;
        let rows = stmt.query_map(params![session_id], |row| row.get::<_, String>(0))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(serde_json::from_str(&row?)?);
        }
        Ok(out)
    }

    pub fn delete_history_session(&self, session_id: &str) -> Result<bool, StorageError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let changed = conn.execute(
            "DELETE FROM history_sessions WHERE id = ?1",
            params![session_id],
        )?;
        Ok(changed > 0)
    }

    pub fn clear_history(&self) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute("DELETE FROM history_sessions", [])?;
        Ok(())
    }

    pub fn list_knowledge(&self) -> Result<Vec<LocalKnowledgeItem>, StorageError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let mut stmt = conn.prepare(
            "SELECT id, category, content, updated_at FROM user_knowledge ORDER BY updated_at DESC",
        )?;
        let rows = stmt.query_map([], |row| {
            Ok(LocalKnowledgeItem {
                id: row.get(0)?,
                category: row.get(1)?,
                content: row.get(2)?,
                updated_at: row.get::<_, i64>(3)? as u64,
            })
        })?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row?);
        }
        Ok(out)
    }

    pub fn upsert_knowledge(&self, item: &LocalKnowledgeItem) -> Result<(), StorageError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        conn.execute(
            "INSERT INTO user_knowledge (id, category, content, updated_at)
             VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(id) DO UPDATE SET
               category = excluded.category,
               content = excluded.content,
               updated_at = excluded.updated_at",
            params![item.id, item.category, item.content, item.updated_at as i64],
        )?;
        Ok(())
    }

    pub fn delete_knowledge(&self, id: &str) -> Result<bool, StorageError> {
        let conn = self.conn.lock().unwrap_or_else(|e| e.into_inner());
        let changed = conn.execute("DELETE FROM user_knowledge WHERE id = ?1", params![id])?;
        Ok(changed > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use copilot_contracts::{TranscriptSource, TranscriptStatus};

    fn seg(id: &str, text: &str) -> TranscriptSegment {
        TranscriptSegment {
            id: id.try_into().unwrap(),
            session_id: "sess-1".try_into().unwrap(),
            source: TranscriptSource::System,
            text: text.into(),
            timestamp: 100,
            status: TranscriptStatus::Final,
            language: Some("es".into()),
        }
    }

    #[test]
    fn settings_persist_across_reopen() {
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("copilot.db");

        {
            let st = Storage::open(&db_path).unwrap();
            assert!(!st.load_settings().unwrap().history_enabled);
            let s = AppSettings {
                history_enabled: true,
                suggestion_style: SuggestionStyle::Executive,
                vocabulary_prompt: "Fastify, WASAPI".into(),
                ..Default::default()
            };
            st.save_settings(&s).unwrap();
        }

        let reopened = Storage::open(&db_path).unwrap();
        let loaded = reopened.load_settings().unwrap();
        assert!(loaded.history_enabled);
        assert_eq!(loaded.suggestion_style, SuggestionStyle::Executive);
        assert_eq!(loaded.vocabulary_prompt, "Fastify, WASAPI");
    }

    #[test]
    fn history_is_never_saved_when_disabled_and_can_be_cleared() {
        let st = Storage::open_in_memory().unwrap();
        // Disabled by default
        assert!(
            !st.save_history_session("s1", 10, 20, &[seg("sys:1", "Hola")])
                .unwrap()
        );
        assert!(st.list_history_sessions().unwrap().is_empty());

        // Enable opt-in history
        let mut cfg = st.load_settings().unwrap();
        cfg.history_enabled = true;
        st.save_settings(&cfg).unwrap();

        assert!(
            st.save_history_session("s1", 10, 20, &[seg("sys:1", "Hola")])
                .unwrap()
        );
        let list = st.list_history_sessions().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].segment_count, 1);
        assert_eq!(st.get_history_segments("s1").unwrap().len(), 1);

        assert!(st.delete_history_session("s1").unwrap());
        assert!(st.list_history_sessions().unwrap().is_empty());

        st.save_history_session("s2", 30, 40, &[seg("sys:2", "Adiós")])
            .unwrap();
        st.clear_history().unwrap();
        assert!(st.list_history_sessions().unwrap().is_empty());
    }

    #[test]
    fn knowledge_crud_works() {
        let st = Storage::open_in_memory().unwrap();
        st.upsert_knowledge(&LocalKnowledgeItem {
            id: "k1".into(),
            category: "stack".into(),
            content: "Rust + Tauri 2".into(),
            updated_at: 500,
        })
        .unwrap();
        assert_eq!(st.list_knowledge().unwrap().len(), 1);
        assert!(st.delete_knowledge("k1").unwrap());
        assert!(st.list_knowledge().unwrap().is_empty());
    }
}
