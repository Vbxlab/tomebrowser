//! TomeBrowser — crate racine pour les tests d'intégration.
//! Permet aux tests dans `tests/` d'accéder aux modules internes.

pub mod api;
pub mod auth;
pub mod config;
pub mod db;
pub mod files;
pub mod metadata;
pub mod models;
pub mod reader;
pub mod search;
pub mod security;
pub mod templates;
pub mod upload;
pub mod validation;