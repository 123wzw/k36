use anyhow::Result;
use chrono::Utc;
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::PathBuf;
use uuid::Uuid;
use yrs::{Doc, Options, Transact, Update};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Note {
    pub id: String,
    pub title: String,
    pub content: Vec<u8>,
    pub version: i64,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteListItem {
    pub id: String,
    pub title: String,
    pub created_at: chrono::DateTime<Utc>,
    pub updated_at: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteVersion {
    pub id: String,
    pub note_id: String,
    pub version: i64,
    pub title: String,
    pub content: Vec<u8>,
    pub snapshot: Vec<u8>,
    pub created_at: chrono::DateTime<Utc>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NoteVersionInfo {
    pub id: String,
    pub note_id: String,
    pub version: i64,
    pub title: String,
    pub created_at: chrono::DateTime<Utc>,
    pub message: String,
}

pub struct Database {
    conn: Connection,
}

impl Database {
    pub fn new(path: PathBuf) -> Result<Self> {
        let conn = Connection::open(path)?;
        Self::init_schema(&conn)?;
        Ok(Self { conn })
    }

    fn init_schema(conn: &Connection) -> Result<()> {
        conn.execute(
            "CREATE TABLE IF NOT EXISTS notes (
                id TEXT PRIMARY KEY,
                title TEXT NOT NULL DEFAULT '',
                content BLOB NOT NULL DEFAULT '',
                version INTEGER NOT NULL DEFAULT 0,
                checksum TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                updated_at TEXT NOT NULL
            )",
            [],
        )?;

        conn.execute(
            "CREATE TABLE IF NOT EXISTS note_versions (
                id TEXT PRIMARY KEY,
                note_id TEXT NOT NULL,
                version INTEGER NOT NULL,
                title TEXT NOT NULL DEFAULT '',
                content BLOB NOT NULL DEFAULT '',
                snapshot BLOB NOT NULL DEFAULT '',
                message TEXT NOT NULL DEFAULT '',
                created_at TEXT NOT NULL,
                FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE
            )",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_notes_updated_at ON notes(updated_at DESC)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_note_versions_note_id ON note_versions(note_id)",
            [],
        )?;

        conn.execute(
            "CREATE INDEX IF NOT EXISTS idx_note_versions_version ON note_versions(note_id, version DESC)",
            [],
        )?;

        Ok(())
    }

    pub fn create_note(&mut self) -> Result<String> {
        let id = Uuid::new_v4().to_string();
        let now = Utc::now();
        let empty_content: Vec<u8> = Vec::new();
        let checksum = Self::compute_checksum(&empty_content);
        
        self.conn.execute(
            "INSERT INTO notes (id, content, checksum, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                id,
                empty_content,
                checksum,
                now.to_rfc3339(),
                now.to_rfc3339(),
            ],
        )?;

        self.create_version_snapshot(&id, 0, "", &empty_content, "创建笔记")?;

        Ok(id)
    }

    pub fn get_note(&self, id: &str) -> Result<Option<Note>> {
        let note = self.conn.query_row(
            "SELECT id, title, content, version, created_at, updated_at 
             FROM notes WHERE id = ?1",
            [id],
            |row| {
                Ok(Note {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    content: row.get(2)?,
                    version: row.get(3)?,
                    created_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(4)?)
                        .map(|dt| dt.with_timezone(&Utc))
                        .unwrap_or(Utc::now()),
                    updated_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(5)?)
                        .map(|dt| dt.with_timezone(&Utc))
                        .unwrap_or(Utc::now()),
                })
            },
        ).optional()?;

        Ok(note)
    }

    pub fn update_note(&mut self, id: &str, title: &str, content: &[u8]) -> Result<()> {
        let now = Utc::now();
        let checksum = Self::compute_checksum(content);
        
        self.conn.execute(
            "UPDATE notes 
             SET title = ?1, content = ?2, checksum = ?3, version = version + 1, updated_at = ?4
             WHERE id = ?5",
            params![
                title,
                content,
                checksum,
                now.to_rfc3339(),
                id,
            ],
        )?;

        let new_version = self.get_note_version(id)?;
        self.create_version_snapshot(id, new_version, title, content, "自动保存")?;

        Ok(())
    }

    fn create_version_snapshot(&mut self, note_id: &str, version: i64, title: &str, content: &[u8], message: &str) -> Result<()> {
        let version_id = Uuid::new_v4().to_string();
        let now = Utc::now();
        
        let snapshot = if content.is_empty() {
            Vec::new()
        } else {
            Self::extract_yjs_snapshot(content)?
        };

        self.conn.execute(
            "INSERT INTO note_versions (id, note_id, version, title, content, snapshot, message, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                version_id,
                note_id,
                version,
                title,
                content,
                snapshot,
                message,
                now.to_rfc3339(),
            ],
        )?;

        Ok(())
    }

    fn extract_yjs_snapshot(content: &[u8]) -> Result<Vec<u8>> {
        if content.is_empty() {
            return Ok(Vec::new());
        }

        let doc = Doc::with_options(Options {
            skip_gc: true,
            ..Default::default()
        });

        {
            let mut txn = doc.transact_mut();
            if let Ok(update) = Update::decode_v1(content) {
                txn.apply_update(update);
            }
        }

        let txn = doc.transact();
        let snapshot = txn.encode_state_as_update_v1(&[])?;
        Ok(snapshot)
    }

    pub fn get_note_version(&self, note_id: &str) -> Result<i64> {
        let version = self.conn.query_row(
            "SELECT version FROM notes WHERE id = ?1",
            [note_id],
            |row| row.get(0),
        ).optional()?;
        Ok(version.unwrap_or(0))
    }

    pub fn get_note_versions(&self, note_id: &str) -> Result<Vec<NoteVersionInfo>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, note_id, version, title, created_at, message
             FROM note_versions 
             WHERE note_id = ?1
             ORDER BY version DESC",
        )?;

        let versions = stmt.query_map([note_id], |row| {
            Ok(NoteVersionInfo {
                id: row.get(0)?,
                note_id: row.get(1)?,
                version: row.get(2)?,
                title: row.get(3)?,
                created_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(4)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or(Utc::now()),
                message: row.get(5)?,
            })
        })?;

        let mut result = Vec::new();
        for version in versions {
            result.push(version?);
        }

        Ok(result)
    }

    pub fn get_note_version_snapshot(&self, note_id: &str, version: i64) -> Result<Option<NoteVersion>> {
        let result = self.conn.query_row(
            "SELECT id, note_id, version, title, content, snapshot, created_at, message
             FROM note_versions 
             WHERE note_id = ?1 AND version = ?2",
            params![note_id, version],
            |row| {
                Ok(NoteVersion {
                    id: row.get(0)?,
                    note_id: row.get(1)?,
                    version: row.get(2)?,
                    title: row.get(3)?,
                    content: row.get(4)?,
                    snapshot: row.get(5)?,
                    created_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(6)?)
                        .map(|dt| dt.with_timezone(&Utc))
                        .unwrap_or(Utc::now()),
                    message: row.get(7)?,
                })
            },
        ).optional()?;

        Ok(result)
    }

    pub fn restore_version(&mut self, note_id: &str, version: i64) -> Result<()> {
        let snapshot = self.get_note_version_snapshot(note_id, version)?;
        
        if let Some(snap) = snapshot {
            let now = Utc::now();
            let checksum = Self::compute_checksum(&snap.content);
            
            self.conn.execute(
                "UPDATE notes 
                 SET title = ?1, content = ?2, checksum = ?3, version = version + 1, updated_at = ?4
                 WHERE id = ?5",
                params![
                    snap.title,
                    snap.content,
                    checksum,
                    now.to_rfc3339(),
                    note_id,
                ],
            )?;

            let new_version = self.get_note_version(note_id)?;
            self.create_version_snapshot(
                note_id, 
                new_version, 
                &snap.title, 
                &snap.content, 
                &format!("恢复到版本 {}", version)
            )?;
        }

        Ok(())
    }

    pub fn merge_note_from_peer(&mut self, peer_note: Note, peer_checksum: &[u8]) -> Result<bool> {
        let existing = self.get_note(&peer_note.id)?;
        
        match existing {
            Some(mut existing_note) => {
                let existing_checksum = Self::compute_checksum(&existing_note.content);
                if &existing_checksum == peer_checksum {
                    return Ok(false);
                }

                let merged_content = Self::merge_crdt_updates(&existing_note.content, &peer_note.content)?;
                let merged_checksum = Self::compute_checksum(&merged_content);

                if merged_content != existing_note.content {
                    let now = Utc::now();
                    existing_note.content = merged_content;
                    existing_note.title = if peer_note.title.is_empty() {
                        existing_note.title
                    } else {
                        peer_note.title
                    };
                    
                    self.conn.execute(
                        "UPDATE notes 
                         SET title = ?1, content = ?2, checksum = ?3, version = version + 1, updated_at = ?4
                         WHERE id = ?5",
                        params![
                            existing_note.title,
                            existing_note.content,
                            merged_checksum,
                            now.to_rfc3339(),
                            peer_note.id,
                        ],
                    )?;

                    let new_version = self.get_note_version(&peer_note.id)?;
                    self.create_version_snapshot(
                        &peer_note.id,
                        new_version,
                        &existing_note.title,
                        &existing_note.content,
                        "同步合并"
                    )?;

                    return Ok(true);
                }
                Ok(false)
            }
            None => {
                let now = Utc::now();
                let checksum = Self::compute_checksum(&peer_note.content);
                self.conn.execute(
                    "INSERT INTO notes (id, title, content, checksum, version, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        peer_note.id,
                        peer_note.title,
                        peer_note.content,
                        checksum,
                        peer_note.version,
                        now.to_rfc3339(),
                        now.to_rfc3339(),
                    ],
                )?;

                self.create_version_snapshot(
                    &peer_note.id,
                    peer_note.version,
                    &peer_note.title,
                    &peer_note.content,
                    "同步创建"
                )?;

                Ok(true)
            }
        }
    }

    fn merge_crdt_updates(local: &[u8], remote: &[u8]) -> Result<Vec<u8>> {
        if local.is_empty() {
            return Ok(remote.to_vec());
        }
        if remote.is_empty() {
            return Ok(local.to_vec());
        }

        let doc = Doc::with_options(Options {
            skip_gc: true,
            ..Default::default()
        });
        
        {
            let mut txn = doc.transact_mut();
            if !local.is_empty() {
                match Update::decode_v1(local) {
                    Ok(update) => {
                        txn.apply_update(update);
                    }
                    Err(_) => {}
                }
            }
            if !remote.is_empty() {
                match Update::decode_v1(remote) {
                    Ok(update) => {
                        txn.apply_update(update);
                    }
                    Err(_) => {}
                }
            }
        }

        let txn = doc.transact();
        let merged = txn.encode_state_as_update_v1(&[])?;
        Ok(merged)
    }

    pub fn delete_note(&mut self, id: &str) -> Result<()> {
        self.conn.execute("DELETE FROM notes WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn list_notes(&self) -> Result<Vec<NoteListItem>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, created_at, updated_at 
             FROM notes 
             ORDER BY updated_at DESC",
        )?;

        let notes = stmt.query_map([], |row| {
            Ok(NoteListItem {
                id: row.get(0)?,
                title: row.get(1)?,
                created_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(2)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or(Utc::now()),
                updated_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(3)?)
                    .map(|dt| dt.with_timezone(&Utc))
                    .unwrap_or(Utc::now()),
            })
        })?;

        let mut result = Vec::new();
        for note in notes {
            result.push(note?);
        }

        Ok(result)
    }

    pub fn get_all_notes_for_sync(&self) -> Result<Vec<(Note, Vec<u8>)>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, content, version, checksum, created_at, updated_at 
             FROM notes",
        )?;

        let notes = stmt.query_map([], |row| {
            let checksum_str: String = row.get(4)?;
            let checksum = hex::decode(&checksum_str).unwrap_or_default();
            
            Ok((
                Note {
                    id: row.get(0)?,
                    title: row.get(1)?,
                    content: row.get(2)?,
                    version: row.get(3)?,
                    created_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(5)?)
                        .map(|dt| dt.with_timezone(&Utc))
                        .unwrap_or(Utc::now()),
                    updated_at: chrono::DateTime::parse_from_rfc3339(&row.get::<_, String>(6)?)
                        .map(|dt| dt.with_timezone(&Utc))
                        .unwrap_or(Utc::now()),
                },
                checksum,
            ))
        })?;

        let mut result = Vec::new();
        for note in notes {
            result.push(note?);
        }

        Ok(result)
    }

    pub fn compute_checksum(content: &[u8]) -> String {
        let mut hasher = Sha256::new();
        hasher.update(content);
        hex::encode(hasher.finalize())
    }

    pub fn get_note_checksum(&self, id: &str) -> Result<Option<String>> {
        let result = self.conn.query_row(
            "SELECT checksum FROM notes WHERE id = ?1",
            [id],
            |row| row.get(0),
        ).optional()?;
        Ok(result)
    }
}
