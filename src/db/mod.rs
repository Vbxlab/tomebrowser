use crate::models::{File, Metadata, Permission, ReadingProgress, User};
use std::path::PathBuf;

type DbResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

pub trait Database: Send + Sync {
    // Users
    fn create_user(&self, user: &User) -> DbResult<()>;
    fn get_user(&self, id: i64) -> DbResult<Option<User>>;
    fn get_user_by_username(&self, username: &str) -> DbResult<Option<User>>;
    fn get_user_by_email(&self, email: &str) -> DbResult<Option<User>>;
    fn list_users(&self) -> DbResult<Vec<User>>;
    fn update_user(&self, user: &User) -> DbResult<()>;
    fn delete_user(&self, id: i64) -> DbResult<()>;
    fn count_users(&self) -> DbResult<i64>;

    // Permissions
    fn create_permission(&self, perm: &Permission) -> DbResult<()>;
    fn update_permission(&self, perm: &Permission) -> DbResult<()>;
    fn get_permission(&self, id: i64) -> DbResult<Option<Permission>>;
    fn list_permissions(&self, user_id: i64) -> DbResult<Vec<Permission>>;
    fn delete_permission(&self, id: i64) -> DbResult<()>;

    // Reading progress
    fn get_reading_progress(&self, user_id: i64, path: &PathBuf) -> DbResult<Option<ReadingProgress>>;
    fn set_reading_progress(&self, progress: &ReadingProgress) -> DbResult<()>;

    // Metadata
    fn get_metadata(&self, path: &PathBuf) -> DbResult<Option<Metadata>>;
    fn set_metadata(&self, metadata: &Metadata) -> DbResult<()>;
    fn search_metadata(&self, query: &str) -> DbResult<Vec<Metadata>>;

    // File listing (optional, for indexed search)
    fn list_files(&self, path: &PathBuf) -> DbResult<Vec<File>>;

    // Migrations
    fn run_migrations(&self) -> DbResult<()>;

    // Settings (optionnels : no-op par défaut)
    fn get_setting(&self, key: &str) -> DbResult<Option<String>> {
        let _ = key;
        Ok(None)
    }
    fn set_setting(&self, key: &str, value: &str) -> DbResult<()> {
        let _ = (key, value);
        Ok(())
    }
}

#[cfg(feature = "db-sqlite")]
pub mod sqlite;

#[cfg(feature = "db-mariadb")]
pub mod mariadb;

#[cfg(feature = "db-postgres")]
pub mod postgres;