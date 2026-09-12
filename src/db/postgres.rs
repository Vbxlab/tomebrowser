use super::Database;
use crate::models::{File, Metadata, Permission, ReadingProgress, User};
use std::path::PathBuf;

type DbResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

/// Backend PostgreSQL — nécessite la feature `db-postgres`.
///
/// Implémentation de stub : les méthodes retournent `Err("not implemented")`.
/// L'implémentation complète utilisera sqlx avec un pool de connexions.
pub struct PostgresDb;

impl PostgresDb {
    pub fn new() -> Self {
        Self
    }
}

fn err<T>() -> DbResult<T> {
    Err("PostgreSQL backend not yet implemented".into())
}

impl Database for PostgresDb {
    fn run_migrations(&self) -> DbResult<()> {
        err()
    }

    fn create_user(&self, _user: &User) -> DbResult<()> {
        err()
    }
    fn get_user(&self, _id: i64) -> DbResult<Option<User>> {
        err()
    }
    fn get_user_by_username(&self, _username: &str) -> DbResult<Option<User>> {
        err()
    }
    fn get_user_by_email(&self, _email: &str) -> DbResult<Option<User>> {
        err()
    }
    fn list_users(&self) -> DbResult<Vec<User>> {
        err()
    }
    fn update_user(&self, _user: &User) -> DbResult<()> {
        err()
    }
    fn delete_user(&self, _id: i64) -> DbResult<()> {
        err()
    }
    fn count_users(&self) -> DbResult<i64> {
        err()
    }

    fn create_permission(&self, _perm: &Permission) -> DbResult<()> {
        err()
    }
    fn list_permissions(&self, _user_id: i64) -> DbResult<Vec<Permission>> {
        err()
    }
    fn delete_permission(&self, _id: i64) -> DbResult<()> {
        err()
    }

    fn get_reading_progress(&self, _user_id: i64, _path: &PathBuf) -> DbResult<Option<ReadingProgress>> {
        err()
    }
    fn set_reading_progress(&self, _progress: &ReadingProgress) -> DbResult<()> {
        err()
    }

    fn get_metadata(&self, _path: &PathBuf) -> DbResult<Option<Metadata>> {
        err()
    }
    fn set_metadata(&self, _metadata: &Metadata) -> DbResult<()> {
        err()
    }
    fn search_metadata(&self, _query: &str) -> DbResult<Vec<Metadata>> {
        err()
    }

    fn list_files(&self, _path: &PathBuf) -> DbResult<Vec<File>> {
        err()
    }
}