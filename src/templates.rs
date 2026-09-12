use askama::Template;
use crate::models::{User, Permission};

/// Données de contexte partagées par tous les templates.
#[derive(Debug, Clone)]
pub struct TemplateCtx {
    pub current_user: Option<User>,
}

impl Default for TemplateCtx {
    fn default() -> Self {
        Self { current_user: None }
    }
}

/// Page de connexion / inscription.
#[derive(Debug, Clone, Template)]
#[template(path = "login.html")]
pub struct LoginTemplate {
    pub current_user: Option<User>,
}

/// Page de profil utilisateur (/account).
#[derive(Debug, Clone, Template)]
#[template(path = "account.html")]
pub struct AccountTemplate {
    pub current_user: Option<User>,
    pub username: String,
    pub email: String,
    pub is_admin: bool,
    pub created_at: String,
    pub rgpd_consent_at: Option<String>,
}

/// Entrée utilisateur pour le panneau admin.
#[derive(Debug, Clone)]
pub struct AdminUserEntry {
    pub id: i64,
    pub username: String,
    pub email: String,
    pub is_admin: bool,
    pub created_at: String,
    pub permissions: Vec<Permission>,
}

/// Page d'administration (/admin).
#[derive(Debug, Clone, Template)]
#[template(path = "admin.html")]
pub struct AdminTemplate {
    pub current_user: Option<User>,
    pub users: Vec<AdminUserEntry>,
}

/// Page de politique de confidentialité (/privacy).
#[derive(Debug, Clone, Template)]
#[template(path = "privacy.html")]
pub struct PrivacyTemplate {
    pub current_user: Option<User>,
}

/// Une entrée du fil d'Ariane (breadcrumb).
#[derive(Debug, Clone)]
pub struct BreadcrumbEntry {
    pub name: String,
    pub path: String,
}

/// Une entrée de fichier/dossier pour le template browse.
#[derive(Debug, Clone)]
pub struct BrowseEntry {
    pub name: String,
    pub is_directory: bool,
    pub size_display: String,
    pub icon: String,
    pub link_path: String,
}

/// Page de navigation des dossiers.
#[derive(Debug, Clone, Template)]
#[template(path = "browse.html")]
pub struct BrowseTemplate {
    pub current_user: Option<User>,
    pub current_path: String,
    pub current_path_display: String,
    pub breadcrumbs: Vec<BreadcrumbEntry>,
    pub entries: Vec<BrowseEntry>,
    pub can_write: bool,
}

/// Page d'erreur (403, 404, etc.).
#[derive(Debug, Clone, Template)]
#[template(path = "error.html")]
pub struct ErrorTemplate {
    pub current_user: Option<User>,
    pub status_code: u16,
    pub message: String,
}

/// Page de lecture (reader).
#[derive(Debug, Clone, Template)]
#[template(path = "reader.html")]
pub struct ReaderTemplate {
    pub current_user: Option<User>,
    pub file_path: String,
    pub file_format: String, // "epub", "pdf", "other"
    pub parent_path: String,
    pub progress: Option<f32>,         // Pour PDF : 0.0-1.0
    pub progress_cfi: Option<String>,  // Pour EPUB : CFI
}

/// Un résultat de recherche pour le template.
#[derive(Debug, Clone)]
pub struct SearchEntry {
    pub file_path: String,
    pub title: String,
    pub author: Option<String>,
    pub parent_path: String,
    pub format: String,
    pub icon: String,
    pub has_cover: bool,
}

/// Page de recherche (/search).
#[derive(Debug, Clone, Template)]
#[template(path = "search.html")]
pub struct SearchTemplate {
    pub current_user: Option<User>,
    pub query: String,
    pub results: Vec<SearchEntry>,
    pub current_page: usize,
    pub total_pages: usize,
    pub total_results: usize,
}