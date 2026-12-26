use super::Database;
use crate::models::{File, Metadata, Permission, ReadingProgress, User};
use chrono::{DateTime, Utc};
use rusqlite::{params, Connection};
use std::path::PathBuf;
use std::sync::Mutex;

type DbResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub struct SqliteDb {
    conn: Mutex<Connection>,
}

impl SqliteDb {
    pub fn open(path: &std::path::Path) -> DbResult<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL;\n\
             PRAGMA foreign_keys = ON;\n\
             PRAGMA busy_timeout = 5000;",
        )?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    pub fn open_in_memory() -> DbResult<Self> {
        let conn = Connection::open_in_memory()?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }
}

fn parse_datetime(s: &str) -> DbResult<DateTime<Utc>> {
    Ok(DateTime::parse_from_rfc3339(s)?.with_timezone(&Utc))
}

fn parse_datetime_col(row: &rusqlite::Row, idx: usize) -> DbResult<DateTime<Utc>> {
    let s: String = row.get(idx)?;
    parse_datetime(&s)
}

impl Database for SqliteDb {
    fn run_migrations(&self) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        let sql = include_str!("../../migrations/sqlite/001_init.sql");
        conn.execute_batch(sql)?;
        let sql2 = include_str!("../../migrations/sqlite/002_settings.sql");
        conn.execute_batch(sql2)?;
        tracing::info!("Migrations SQLite appliquées");
        Ok(())
    }

    fn get_setting(&self, key: &str) -> DbResult<Option<String>> {
        let conn = self.conn.lock().unwrap();
        let result = conn
            .query_row(
                "SELECT value FROM settings WHERE key = ?1",
                params![key],
                |row| row.get::<_, String>(0),
            )
            .ok();
        Ok(result)
    }

    fn set_setting(&self, key: &str, value: &str) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2)\
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }

    fn create_user(&self, user: &User) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO users (username, email, password_hash, is_admin, rgpd_consent_at, created_at, updated_at)\n\
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                user.username,
                user.email,
                user.password_hash,
                user.is_admin as i64,
                user.rgpd_consent_at.map(|dt| dt.to_rfc3339()),
                user.created_at.to_rfc3339(),
                user.updated_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn get_user(&self, id: i64) -> DbResult<Option<User>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, username, email, password_hash, is_admin, rgpd_consent_at, created_at, updated_at\n\
             FROM users WHERE id = ?1",
        )?;
        let user = stmt
            .query_row(params![id], |row| {
                let rgpd: Option<String> = row.get(5)?;
                Ok(User {
                    id: row.get(0)?,
                    username: row.get(1)?,
                    email: row.get(2)?,
                    password_hash: row.get(3)?,
                    is_admin: row.get::<_, i64>(4)? != 0,
                    rgpd_consent_at: rgpd
                        .as_deref()
                        .and_then(|s| parse_datetime(s).ok()),
                    created_at: parse_datetime_col(row, 6).unwrap_or(Utc::now()),
                    updated_at: parse_datetime_col(row, 7).unwrap_or(Utc::now()),
                })
            })
            .ok();
        Ok(user)
    }

    fn get_user_by_username(&self, username: &str) -> DbResult<Option<User>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, username, email, password_hash, is_admin, rgpd_consent_at, created_at, updated_at\n\
             FROM users WHERE username = ?1",
        )?;
        let user = stmt
            .query_row(params![username], |row| {
                let rgpd: Option<String> = row.get(5)?;
                Ok(User {
                    id: row.get(0)?,
                    username: row.get(1)?,
                    email: row.get(2)?,
                    password_hash: row.get(3)?,
                    is_admin: row.get::<_, i64>(4)? != 0,
                    rgpd_consent_at: rgpd
                        .as_deref()
                        .and_then(|s| parse_datetime(s).ok()),
                    created_at: parse_datetime_col(row, 6).unwrap_or(Utc::now()),
                    updated_at: parse_datetime_col(row, 7).unwrap_or(Utc::now()),
                })
            })
            .ok();
        Ok(user)
    }

    fn get_user_by_email(&self, email: &str) -> DbResult<Option<User>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, username, email, password_hash, is_admin, rgpd_consent_at, created_at, updated_at\n\
             FROM users WHERE email = ?1",
        )?;
        let user = stmt
            .query_row(params![email], |row| {
                let rgpd: Option<String> = row.get(5)?;
                Ok(User {
                    id: row.get(0)?,
                    username: row.get(1)?,
                    email: row.get(2)?,
                    password_hash: row.get(3)?,
                    is_admin: row.get::<_, i64>(4)? != 0,
                    rgpd_consent_at: rgpd
                        .as_deref()
                        .and_then(|s| parse_datetime(s).ok()),
                    created_at: parse_datetime_col(row, 6).unwrap_or(Utc::now()),
                    updated_at: parse_datetime_col(row, 7).unwrap_or(Utc::now()),
                })
            })
            .ok();
        Ok(user)
    }

    fn list_users(&self) -> DbResult<Vec<User>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, username, email, password_hash, is_admin, rgpd_consent_at, created_at, updated_at\n\
             FROM users ORDER BY id",
        )?;
        let users = stmt
            .query_map([], |row| {
                let rgpd: Option<String> = row.get(5)?;
                Ok(User {
                    id: row.get(0)?,
                    username: row.get(1)?,
                    email: row.get(2)?,
                    password_hash: row.get(3)?,
                    is_admin: row.get::<_, i64>(4)? != 0,
                    rgpd_consent_at: rgpd
                        .as_deref()
                        .and_then(|s| parse_datetime(s).ok()),
                    created_at: parse_datetime_col(row, 6).unwrap_or(Utc::now()),
                    updated_at: parse_datetime_col(row, 7).unwrap_or(Utc::now()),
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(users)
    }

    fn update_user(&self, user: &User) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE users SET username = ?1, email = ?2, password_hash = ?3, is_admin = ?4,\n\
             rgpd_consent_at = ?5, updated_at = ?6 WHERE id = ?7",
            params![
                user.username,
                user.email,
                user.password_hash,
                user.is_admin as i64,
                user.rgpd_consent_at.map(|dt| dt.to_rfc3339()),
                user.updated_at.to_rfc3339(),
                user.id,
            ],
        )?;
        Ok(())
    }

    fn delete_user(&self, id: i64) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM users WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn count_users(&self) -> DbResult<i64> {
        let conn = self.conn.lock().unwrap();
        let count: i64 = conn.query_row("SELECT COUNT(*) FROM users", [], |row| row.get(0))?;
        Ok(count)
    }

    fn create_permission(&self, perm: &Permission) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        // Upsert : si la permission (user_id, path) existe déjà, on met à jour
        conn.execute(
            "INSERT INTO permissions (user_id, path, can_read, can_write, can_delete)\n\
             VALUES (?1, ?2, ?3, ?4, ?5)\n\
             ON CONFLICT(user_id, path) DO UPDATE SET can_read = ?3, can_write = ?4, can_delete = ?5",
            params![
                perm.user_id,
                perm.path.to_string_lossy(),
                perm.can_read as i64,
                perm.can_write as i64,
                perm.can_delete as i64,
            ],
        )?;
        Ok(())
    }

    fn update_permission(&self, perm: &Permission) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "UPDATE permissions SET can_read = ?1, can_write = ?2, can_delete = ?3 WHERE id = ?4",
            params![
                perm.can_read as i64,
                perm.can_write as i64,
                perm.can_delete as i64,
                perm.id,
            ],
        )?;
        Ok(())
    }

    fn get_permission(&self, id: i64) -> DbResult<Option<Permission>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, user_id, path, can_read, can_write, can_delete\n\
             FROM permissions WHERE id = ?1",
        )?;
        let perm = stmt
            .query_row(params![id], |row| {
                Ok(Permission {
                    id: row.get(0)?,
                    user_id: row.get(1)?,
                    path: PathBuf::from(row.get::<_, String>(2)?),
                    can_read: row.get::<_, i64>(3)? != 0,
                    can_write: row.get::<_, i64>(4)? != 0,
                    can_delete: row.get::<_, i64>(5)? != 0,
                })
            })
            .ok();
        Ok(perm)
    }

    fn list_permissions(&self, user_id: i64) -> DbResult<Vec<Permission>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, user_id, path, can_read, can_write, can_delete\n\
             FROM permissions WHERE user_id = ?1 ORDER BY path",
        )?;
        let perms = stmt
            .query_map(params![user_id], |row| {
                Ok(Permission {
                    id: row.get(0)?,
                    user_id: row.get(1)?,
                    path: PathBuf::from(row.get::<_, String>(2)?),
                    can_read: row.get::<_, i64>(3)? != 0,
                    can_write: row.get::<_, i64>(4)? != 0,
                    can_delete: row.get::<_, i64>(5)? != 0,
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(perms)
    }

    fn delete_permission(&self, id: i64) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute("DELETE FROM permissions WHERE id = ?1", params![id])?;
        Ok(())
    }

    fn get_reading_progress(&self, user_id: i64, path: &PathBuf) -> DbResult<Option<ReadingProgress>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, user_id, file_path, progress, last_read_at\n\
             FROM reading_progress WHERE user_id = ?1 AND file_path = ?2",
        )?;
        let progress = stmt
            .query_row(params![user_id, path.to_string_lossy()], |row| {
                let last_read: String = row.get(4)?;
                Ok(ReadingProgress {
                    id: row.get(0)?,
                    user_id: row.get(1)?,
                    file_path: PathBuf::from(row.get::<_, String>(2)?),
                    progress: row.get(3)?,
                    last_read_at: parse_datetime(&last_read).unwrap_or(Utc::now()),
                })
            })
            .ok();
        Ok(progress)
    }

    fn set_reading_progress(&self, progress: &ReadingProgress) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO reading_progress (user_id, file_path, progress, last_read_at)\n\
             VALUES (?1, ?2, ?3, ?4)\n\
             ON CONFLICT(user_id, file_path) DO UPDATE SET progress = ?3, last_read_at = ?4",
            params![
                progress.user_id,
                progress.file_path.to_string_lossy(),
                progress.progress,
                progress.last_read_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn get_metadata(&self, path: &PathBuf) -> DbResult<Option<Metadata>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, file_path, title, author, description, cover_path\n\
             FROM metadata_cache WHERE file_path = ?1",
        )?;
        let meta = stmt
            .query_row(params![path.to_string_lossy()], |row| {
                Ok(Metadata {
                    id: row.get(0)?,
                    file_path: PathBuf::from(row.get::<_, String>(1)?),
                    title: row.get(2)?,
                    author: row.get(3)?,
                    description: row.get(4)?,
                    cover_path: row.get::<_, Option<String>>(5)?.map(PathBuf::from),
                })
            })
            .ok();
        Ok(meta)
    }

    fn set_metadata(&self, metadata: &Metadata) -> DbResult<()> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO metadata_cache (file_path, title, author, description, cover_path, updated_at)\n\
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)\n\
             ON CONFLICT(file_path) DO UPDATE SET title = ?2, author = ?3, description = ?4, cover_path = ?5, updated_at = ?6",
            params![
                metadata.file_path.to_string_lossy(),
                metadata.title,
                metadata.author,
                metadata.description,
                metadata.cover_path.as_ref().map(|p| p.to_string_lossy().to_string()),
                Utc::now().to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn search_metadata(&self, query: &str) -> DbResult<Vec<Metadata>> {
        let conn = self.conn.lock().unwrap();
        let mut stmt = conn.prepare(
            "SELECT id, file_path, title, author, description, cover_path\n\
             FROM metadata_cache WHERE title LIKE ?1 OR author LIKE ?1 OR file_path LIKE ?1",
        )?;
        let pattern = format!("%{}%", query);
        let results = stmt
            .query_map(params![pattern], |row| {
                Ok(Metadata {
                    id: row.get(0)?,
                    file_path: PathBuf::from(row.get::<_, String>(1)?),
                    title: row.get(2)?,
                    author: row.get(3)?,
                    description: row.get(4)?,
                    cover_path: row.get::<_, Option<String>>(5)?.map(PathBuf::from),
                })
            })?
            .filter_map(|r| r.ok())
            .collect();
        Ok(results)
    }

    fn list_files(&self, _path: &PathBuf) -> DbResult<Vec<File>> {
        // L'indexation des fichiers n'est pas encore implémentée — listing direct du système de fichiers.
        Ok(vec![])
    }
}