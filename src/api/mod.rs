use askama::Template;
use axum::{
    extract::{Query, State},
    response::{Html, IntoResponse, Redirect, Response},
    routing::{get, post},
    Json, Router,
};
use axum::extract::Multipart;
use tower_http::services::ServeDir;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

use crate::auth::{self, SessionStore, SESSION_COOKIE_NAME};
use crate::config::Config;
use crate::db::Database;
use crate::files;
use crate::reader;
use crate::models::{User, Metadata};
use crate::security::RateLimiter;
use crate::templates::{
    AccountTemplate, AdminTemplate, BrowseTemplate, ErrorTemplate, LoginTemplate,
ReaderTemplate, AdminUserEntry, SearchTemplate, SearchEntry,
};
use crate::upload;
use crate::validation;
use chrono::Utc;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::RwLock;
use tower_cookies::cookie::Cookie;
use tower_cookies::Cookies;

/// Cache de métadonnées en mémoire (path → Metadata).
pub struct MetadataCache {
    cache: RwLock<HashMap<PathBuf, Metadata>>,
}

impl MetadataCache {
    pub fn new() -> Self {
        Self {
            cache: RwLock::new(HashMap::new()),
        }
    }

    /// Récupère les métadonnées depuis le cache.
    pub fn get(&self, path: &PathBuf) -> Option<Metadata> {
        self.cache.read().ok()?.get(path).cloned()
    }

    /// Insère/met à jour une entrée du cache.
    pub fn put(&self, path: PathBuf, metadata: Metadata) {
        if let Ok(mut cache) = self.cache.write() {
            cache.insert(path, metadata);
        }
    }

    /// Invalide une entrée du cache.
    pub fn invalidate(&self, path: &PathBuf) {
        if let Ok(mut cache) = self.cache.write() {
            cache.remove(path);
        }
    }

    /// Vide tout le cache.
    pub fn clear(&self) {
        if let Ok(mut cache) = self.cache.write() {
            cache.clear();
        }
    }
}

impl Default for MetadataCache {
    fn default() -> Self {
        Self::new()
    }
}

/// État partagé de l'application.
#[derive(Clone)]
pub struct AppState {
    pub db: Arc<dyn Database>,
    pub config: Arc<Config>,
    pub sessions: Arc<SessionStore>,
    pub rate_limiter: Arc<RateLimiter>,
    pub metadata_cache: Arc<MetadataCache>,
    /// Notifié pour déclencher un scan manuel immédiat.
    pub rescan_notify: Arc<tokio::sync::Notify>,
}

pub fn router(state: AppState) -> Router {
    use axum::middleware::{from_fn, from_fn_with_state};
    use crate::security::{rate_limit_middleware, csrf_middleware, security_headers_middleware};
    use tower_cookies::CookieManagerLayer;

    // Routes sensibles au rate limiting (login + register)
    let rate_limited = Router::new()
        .route("/api/login", post(api_login))
        .route("/api/register", post(api_register))
        .layer(from_fn_with_state(state.clone(), rate_limit_middleware));

    Router::new()
        .route("/api/health", get(health))
        // Routes POST qui modifient l'état — protection CSRF
        .route("/api/progress", get(get_progress).post(set_progress))
        .route("/api/admin/permissions", post(create_permission))
        .route("/api/admin/settings", get(get_admin_settings).post(set_admin_settings))
        .route("/api/admin/rescan", post(rescan_now))
        .route("/api/admin/epub-issues", get(get_epub_issues))
        .route("/api/admin/epub-fix", post(fix_epub_file))
        .route("/api/admin/epub-autofix", post(set_epub_autofix))
        .route("/api/admin/permissions/{id}", axum::routing::delete(delete_permission))
        .route("/api/upload", post(upload_handler))
        .route("/api/mkdir", post(mkdir_handler))
        .route("/api/rename", post(rename_handler))
        .route("/api/move", post(move_handler))
        .route("/api/delete", post(delete_handler))
        .route("/account/delete", post(account_delete))
        .route("/account/password", post(account_change_password))
        .route("/logout", get(logout).post(logout))
        // Pages GET
        .route("/login", get(login_page))
        .route("/browse", get(browse))
        .route("/read", get(read_page))
        .route("/account", get(account_page))
        .route("/admin", get(admin_page))
        .route("/api/admin/permissions/user/{user_id}", get(list_user_permissions))
        .nest_service("/static", ServeDir::new("static"))
        .route("/search", get(search_page))
        .route("/api/metadata", get(get_metadata))
        .route("/api/cover", get(get_cover))
        .route("/api/file", get(serve_file_handler))
        // Rate-limited routes
        .merge(rate_limited)
        // Middlewares globaux
        .layer(from_fn(csrf_middleware))
        .layer(from_fn(security_headers_middleware))
        .layer(CookieManagerLayer::new())
        .with_state(state)
}

async fn health() -> &'static str {
    "ok"
}

// --- Page de connexion ---

async fn login_page() -> impl IntoResponse {
    let template = LoginTemplate { current_user: None };
    Html(template.render().unwrap_or_else(|e| format!("Erreur template: {e}")))
}

// --- T035 : API Login ---

#[derive(Deserialize)]
struct LoginRequest {
    username: String,
    password: String,
}

#[derive(Serialize)]
struct AuthResponse {
    success: bool,
    message: String,
    redirect: Option<String>,
}

async fn api_login(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<LoginRequest>,
) -> Response {
    let user = match state.db.get_user_by_username(&req.username) {
        Ok(Some(u)) => u,
        Ok(None) => {
            return (
                axum::http::StatusCode::UNAUTHORIZED,
                Json(AuthResponse {
                    success: false,
                    message: "Identifiants invalides".into(),
                    redirect: None,
                }),
            )
                .into_response();
        }
        Err(e) => {
            tracing::error!("Erreur DB login: {e}");
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(AuthResponse {
                    success: false,
                    message: "Erreur interne".into(),
                    redirect: None,
                }),
            )
                .into_response();
        }
    };

    if !auth::verify_password(&req.password, &user.password_hash).unwrap_or(false) {
        return (
            axum::http::StatusCode::UNAUTHORIZED,
            Json(AuthResponse {
                success: false,
                message: "Identifiants invalides".into(),
                redirect: None,
            }),
        )
            .into_response();
    }

    let token = state.sessions.create_session(user.id);
    cookies.add(
        Cookie::build((SESSION_COOKIE_NAME, token))
            .path("/")
            .http_only(true)
            .same_site(tower_cookies::cookie::SameSite::Lax)
            .max_age(tower_cookies::cookie::time::Duration::hours(24))
            .into(),
    );

    Json(AuthResponse {
        success: true,
        message: "Connexion réussie".into(),
        redirect: Some("/browse".into()),
    })
    .into_response()
}

// --- T034 : API Register ---

#[derive(Deserialize)]
struct RegisterRequest {
    username: String,
    email: String,
    password: String,
    #[serde(default)]
    rgpd_consent: bool,
}

async fn api_register(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<RegisterRequest>,
) -> Response {
    // Validations côté serveur
    if let Err(e) = validation::validate_username(&req.username) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(AuthResponse {
                success: false,
                message: e.message,
                redirect: None,
            }),
        )
            .into_response();
    }
    if let Err(e) = validation::validate_email(&req.email) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(AuthResponse {
                success: false,
                message: e.message,
                redirect: None,
            }),
        )
            .into_response();
    }
    if let Err(e) = validation::validate_password(&req.password) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(AuthResponse {
                success: false,
                message: e.message,
                redirect: None,
            }),
        )
            .into_response();
    }

    // UnicitÉ du username
    if state
        .db
        .get_user_by_username(&req.username)
        .unwrap_or(None)
        .is_some()
    {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(AuthResponse {
                success: false,
                message: "Nom d'utilisateur déjà pris".into(),
                redirect: None,
            }),
        )
            .into_response();
    }

    // UnicitÉ de l'email
    if state
        .db
        .get_user_by_email(&req.email)
        .unwrap_or(None)
        .is_some()
    {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(AuthResponse {
                success: false,
                message: "Email déjà utilisé".into(),
                redirect: None,
            }),
        )
            .into_response();
    }

    // Hash du mot de passe
    let password_hash = match auth::hash_password(&req.password, &state.config.auth) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!("Erreur hash: {e}");
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(AuthResponse {
                    success: false,
                    message: "Erreur interne".into(),
                    redirect: None,
                }),
            )
                .into_response();
        }
    };

    // Premier utilisateur = admin
    let is_first_user = state.db.count_users().unwrap_or(1) == 0;

    let now = Utc::now();
    let user = User {
        id: 0, // Auto-increment côté DB
        username: req.username.clone(),
        email: req.email.clone(),
        password_hash,
        is_admin: is_first_user,
        rgpd_consent_at: Some(now),
        created_at: now,
        updated_at: now,
    };

    if let Err(e) = state.db.create_user(&user) {
        tracing::error!("Erreur création utilisateur: {e}");
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(AuthResponse {
                success: false,
                message: "Erreur lors de la création du compte".into(),
                redirect: None,
            }),
        )
            .into_response();
    }

    // Créer la session pour le nouvel utilisateur
    let created = state.db.get_user_by_username(&user.username).ok().flatten();
    if let Some(u) = created {
        let token = state.sessions.create_session(u.id);
        cookies.add(
            Cookie::build((SESSION_COOKIE_NAME, token))
                .path("/")
                .http_only(true)
                .same_site(tower_cookies::cookie::SameSite::Lax)
                .max_age(tower_cookies::cookie::time::Duration::hours(24))
                .into(),
        );
    }

    Json(AuthResponse {
        success: true,
        message: "Compte créé avec succès".into(),
        redirect: Some("/browse".into()),
    })
    .into_response()
}

// --- T036 : Logout ---

async fn logout(
    State(state): State<AppState>,
    cookies: Cookies,
) -> Redirect {
    if let Some(c) = cookies.get(SESSION_COOKIE_NAME) {
        let token = c.value().to_string();
        state.sessions.destroy_session(&token);
    }
    cookies.remove(
        Cookie::build((SESSION_COOKIE_NAME, ""))
            .path("/")
            .http_only(true)
            .same_site(tower_cookies::cookie::SameSite::Lax)
            .max_age(tower_cookies::cookie::time::Duration::seconds(0))
            .into(),
    );
    Redirect::to("/login")
}

// --- Browse (navigation par répertoire) ---

/// Paramètres de query pour /browse.
#[derive(Deserialize)]
struct BrowseQuery {
    #[serde(default)]
    path: Option<String>,
}

/// Formate une taille en octets de façon lisible.
fn format_size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{} o", bytes)
    } else if bytes < 1024 * 1024 {
        format!("{:.1} Ko", bytes as f64 / 1024.0)
    } else if bytes < 1024 * 1024 * 1024 {
        format!("{:.1} Mo", bytes as f64 / (1024.0 * 1024.0))
    } else {
        format!("{:.1} Go", bytes as f64 / (1024.0 * 1024.0 * 1024.0))
    }
}

/// Génère le fil d'Ariane à partir d'un path relatif.
fn build_breadcrumbs(path: &str) -> Vec<crate::templates::BreadcrumbEntry> {
    let cleaned = path.trim_start_matches('/').trim_end_matches('/');
    if cleaned.is_empty() {
        return vec![];
    }

    let mut result = vec![];
    let parts: Vec<&str> = cleaned.split('/').collect();
    let mut accumulated = String::new();

    for part in parts {
        if !accumulated.is_empty() {
            accumulated.push('/');
        }
        accumulated.push_str(part);
        result.push(crate::templates::BreadcrumbEntry {
            name: part.to_string(),
            path: accumulated.clone(),
        });
    }

    result
}

async fn browse(
    State(state): State<AppState>,
    cookies: Cookies,
    Query(query): Query<BrowseQuery>,
) -> Response {
    // Vérifier que l'utilisateur est connecté via le cookie de session
    let user_id = match cookies.get(SESSION_COOKIE_NAME).and_then(|c| {
        let token = c.value().to_string();
        state.sessions.verify_session(&token)
    }) {
        Some(id) => id,
        None => {
            return Redirect::to("/login").into_response();
        }
    };

    // Récupérer l'utilisateur depuis la DB
    let user = match state.db.get_user(user_id) {
        Ok(Some(u)) => u,
        Ok(None) => {
            return Redirect::to("/login").into_response();
        }
        Err(e) => {
            tracing::error!("Erreur DB get_user: {e}");
            return Html(
                ErrorTemplate {
                    current_user: None,
                    status_code: 500,
                    message: "Erreur interne".to_string(),
                }
                .render()
                .unwrap_or_else(|e| format!("Erreur template: {e}")),
            )
            .into_response();
        }
    };

    // Récupérer les permissions
    let permissions = state.db.list_permissions(user_id).unwrap_or_default();

    // Le path demandé (relatif à la racine de la bibliothèque)
    let requested_path = query.path.unwrap_or_default();

    // Lister le dossier
    match files::list_directory(
        &state.config.library.root,
        &requested_path,
        &permissions,
        user.is_admin,
    ) {
        Ok(entries) => {
            // Construire les entrées pour le template
            let template_entries: Vec<crate::templates::BrowseEntry> = entries
                .iter()
                .map(|e| {
                    let link_path = if requested_path.is_empty() {
                        e.name.clone()
                    } else {
                        format!(
                            "{}/{}",
                        requested_path.trim_start_matches('/').trim_end_matches('/'),
                        e.name
                    )
                    };
                    crate::templates::BrowseEntry {
                        name: e.name.clone(),
                        is_directory: e.is_directory,
                        size_display: if e.is_directory {
                            String::new()
                        } else {
                            format_size(e.size)
                        },
                        icon: if e.is_directory {
                            "📁".to_string()
                        } else {
                            match e.format.as_deref() {
                                Some("epub") => "📕",
                                Some("pdf") => "📄",
                                Some("comic") => "🎒",
                                Some("txt") => "📃",
                                Some("mobi") => "📖",
                                _ => "❓",
                            }
                            .to_string()
                        },
                        link_path,
                    }
                })
                .collect();

            let breadcrumbs = build_breadcrumbs(&requested_path);
            let display = if requested_path.trim().is_empty() {
                "Bibliothèque".to_string()
            } else {
                requested_path
                    .trim_start_matches('/')
                    .trim_end_matches('/')
                    .to_string()
            };

            let can_write = files::check_write_permission(
                &if requested_path.trim().is_empty() {
                    "/".to_string()
                } else {
                    requested_path.clone()
                },
                &permissions,
                user.is_admin,
            );

            let template = BrowseTemplate {
                current_user: Some(user),
                current_path: requested_path.clone(),
                current_path_display: display,
                breadcrumbs,
                entries: template_entries,
                can_write,
            };

            Html(template.render().unwrap_or_else(|e| format!("Erreur template: {e}")))
                .into_response()
        }
        Err(files::FileError::NotFound(path)) => {
            Html(
                ErrorTemplate {
                    current_user: Some(user),
                    status_code: 404,
                    message: format!("Dossier introuvable: {}", path),
                }
                .render()
                .unwrap_or_else(|e| format!("Erreur template: {e}")),
            )
            .into_response()
        }
        Err(files::FileError::Forbidden(path)) => {
            Html(
                ErrorTemplate {
                    current_user: Some(user),
                    status_code: 403,
                    message: format!("Accès refusé: {}", path),
                }
                .render()
                .unwrap_or_else(|e| format!("Erreur template: {e}")),
            )
            .into_response()
        }
        Err(e) => {
            tracing::error!("Erreur listing: {e}");
            Html(
                ErrorTemplate {
                    current_user: Some(user),
                    status_code: 500,
                    message: "Erreur interne".to_string(),
                }
                .render()
                .unwrap_or_else(|e| format!("Erreur template: {e}")),
            )
            .into_response()
        }
    }
}

// --- T027 : Handler GET /read ---

/// Paramètres de query pour /read.
#[derive(Deserialize)]
struct ReadQuery {
    path: String,
}

/// Récupère l'utilisateur connecté depuis les cookies, ou redirige vers /login.
fn get_current_user(
    state: &AppState,
    cookies: &Cookies,
) -> Result<User, Response> {
    let user_id = cookies
        .get(SESSION_COOKIE_NAME)
        .and_then(|c| {
            let token = c.value().to_string();
            state.sessions.verify_session(&token)
        })
        .ok_or_else(|| Redirect::to("/login").into_response())?;

    state
        .db
        .get_user(user_id)
        .map_err(|e| {
            tracing::error!("Erreur DB get_user: {e}");
            Html(
                ErrorTemplate {
                    current_user: None,
                    status_code: 500,
                    message: "Erreur interne".to_string(),
                }
                .render()
                .unwrap_or_else(|e| format!("Erreur template: {e}")),
            )
            .into_response()
        })?
        .and_then(|u| Some(u))
        .ok_or_else(|| Redirect::to("/login").into_response())
}

/// Vérifie que l'utilisateur a le droit d'accéder au path demandé.
fn check_user_permission(state: &AppState, user: &User, path: &str) -> Result<(), Response> {
    let permissions = state.db.list_permissions(user.id).unwrap_or_default();
    if !files::check_path_permission(path, &permissions, user.is_admin) {
        return Err(Html(
            ErrorTemplate {
                current_user: Some(user.clone()),
                status_code: 403,
                message: format!("Accès refusé: {}", path),
            }
            .render()
            .unwrap_or_else(|e| format!("Erreur template: {e}")),
        )
        .into_response());
    }
    Ok(())
}

/// GET /read?path=... — Affiche la page de lecture avec le lecteur approprié.
async fn read_page(
    State(state): State<AppState>,
    cookies: Cookies,
    Query(query): Query<ReadQuery>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Vérifier les permissions
    if let Err(resp) = check_user_permission(&state, &user, &query.path) {
        return resp;
    }

    // Détecter le format
    let file_format = reader::detect_reader_format(&query.path).to_string();
    let parent = reader::parent_path(&query.path);

    // Récupérer la position de lecture sauvegardée
    let progress = state
        .db
        .get_reading_progress(user.id, &std::path::PathBuf::from(&query.path))
        .ok()
        .flatten();

    let (progress_val, progress_cfi) = match &progress {
        Some(p) => {
            // Si on a un CFI non vide, c'est pour EPUB ; sinon c'est un pourcentage
            let cfi = if p.progress >= 0.0 && p.progress <= 1.0 {
                // Pour EPUB, on stocke le CFI dans les metadata ? Non — on n'a que progress (f32).
                // On utilise progress comme pourcentage pour PDF.
                None
            } else {
                None
            };
            (Some(p.progress), cfi)
        }
        None => (None, None),
    };

    let template = ReaderTemplate {
        current_user: Some(user),
        file_path: query.path,
        file_format,
        parent_path: parent,
        progress: progress_val,
        progress_cfi: progress_cfi,
    };

    Html(template.render().unwrap_or_else(|e| format!("Erreur template: {e}")))
        .into_response()
}

// --- T028 : Handler POST /api/progress ---

/// Body pour la sauvegarde de progression.
#[derive(Deserialize)]
struct ProgressRequest {
    file_path: String,
    #[serde(default)]
    progress: Option<f32>,
    #[serde(default)]
    progress_cfi: Option<String>,
}

/// POST /api/progress — Sauvegarde la position de lecture.
async fn set_progress(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<ProgressRequest>,
) -> impl IntoResponse {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp.into_response(),
    };

    // Vérifier les permissions
    if let Err(resp) = check_user_permission(&state, &user, &req.file_path) {
        return resp.into_response();
    }

    // Calculer la valeur de progress à stocker
    // Pour PDF : pourcentage 0.0-1.0 dans `progress`
    // Pour EPUB : on encode le CFI en stockant un hash ou on utilise juste progress
    // Comme le modèle n'a que `progress: f32`, on stocke :
    //   - Pour PDF : la valeur directement (0.0-1.0)
    //   - Pour EPUB : on n'a pas de champ CFI dans le DB, donc on stocke un pourcentage
    //     si disponible, sinon 0.0
    // Note : le champ `progress_cfi` est accepté mais le DB actuel ne le stocke pas
    // dans un champ séparé. On logge pour debug.
    let progress_value = req.progress.unwrap_or(0.0);

    if let Some(ref cfi) = req.progress_cfi {
        tracing::debug!("CFI reçu pour {} (non stocké en DB): {}", req.file_path, cfi);
    }

    let now = Utc::now();
    let reading_progress = crate::models::ReadingProgress {
        id: 0,
        user_id: user.id,
        file_path: std::path::PathBuf::from(&req.file_path),
        progress: progress_value,
        last_read_at: now,
    };

    match state.db.set_reading_progress(&reading_progress) {
        Ok(()) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => {
            tracing::error!("Erreur sauvegarde progression: {e}");
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"status": "error", "message": "Erreur interne"})),
            )
                .into_response()
        }
    }
}

// --- T029 : Handler GET /api/progress ---

/// Paramètres de query pour GET /api/progress.
#[derive(Deserialize)]
struct ProgressQuery {
    file: String,
}

/// GET /api/progress?file=... — Récupère la position de lecture sauvegardée.
async fn get_progress(
    State(state): State<AppState>,
    cookies: Cookies,
    Query(query): Query<ProgressQuery>,
) -> impl IntoResponse {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp.into_response(),
    };

    // Vérifier les permissions
    if let Err(resp) = check_user_permission(&state, &user, &query.file) {
        return resp.into_response();
    }

    match state
        .db
        .get_reading_progress(user.id, &std::path::PathBuf::from(&query.file))
    {
        Ok(Some(p)) => {
            Json(serde_json::json!({
                "progress": p.progress,
                "last_read_at": p.last_read_at.to_rfc3339(),
            }))
            .into_response()
        }
        Ok(None) => {
            Json(serde_json::json!({"progress": null})).into_response()
        }
        Err(e) => {
            tracing::error!("Erreur récupération progression: {e}");
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"status": "error", "message": "Erreur interne"})),
            )
                .into_response()
        }
    }
}

// --- T030 : Handler GET /api/file ---

/// Paramètres de query pour GET /api/file.
#[derive(Deserialize)]
struct FileQuery {
    path: String,
    #[serde(default)]
    download: Option<bool>,
}

/// GET /api/file?path=... — Sert le contenu binaire d'un fichier.
/// Support des Range requests pour les PDF.
async fn serve_file_handler(
    State(state): State<AppState>,
    cookies: Cookies,
    Query(query): Query<FileQuery>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Vérifier les permissions
    if let Err(resp) = check_user_permission(&state, &user, &query.path) {
        return resp;
    }

    // Lire le fichier
    let served = match reader::serve_file(&state.config.library.root, &query.path) {
        Ok(f) => f,
        Err(reader::ReaderError::NotFound(path)) => {
            return (
                axum::http::StatusCode::NOT_FOUND,
                format!("Fichier introuvable: {}", path),
            )
                .into_response();
        }
        Err(reader::ReaderError::PermissionDenied(path)) => {
            return (
                axum::http::StatusCode::FORBIDDEN,
                format!("Accès refusé: {}", path),
            )
                .into_response();
        }
        Err(e) => {
            tracing::error!("Erreur lecture fichier: {e}");
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Erreur interne",
            )
                .into_response();
        }
    };

    // Construire les headers de réponse
    let mut headers = axum::http::HeaderMap::new();

    // Content-Type
    let content_type = served.content_type;
    headers.insert(
        axum::http::header::CONTENT_TYPE,
        axum::http::HeaderValue::from_str(content_type).unwrap_or_else(|_| {
            axum::http::HeaderValue::from_static("application/octet-stream")
        }),
    );

    // Accept-Ranges (pour PDF et autres gros fichiers)
    headers.insert(
        axum::http::header::ACCEPT_RANGES,
        axum::http::HeaderValue::from_static("bytes"),
    );

    // Content-Length
    let total_size = served.size;
    headers.insert(
        axum::http::header::CONTENT_LENGTH,
        axum::http::HeaderValue::from_str(&total_size.to_string()).unwrap(),
    );

    // Content-Disposition (téléchargement si demandé)
    if query.download.unwrap_or(false) {
        let disp = format!("attachment; filename=\"{}\"", served.filename);
        if let Ok(val) = axum::http::HeaderValue::from_str(&disp) {
            headers.insert(axum::http::header::CONTENT_DISPOSITION, val);
        }
    } else {
        let disp = format!("inline; filename=\"{}\"", served.filename);
        if let Ok(val) = axum::http::HeaderValue::from_str(&disp) {
            headers.insert(axum::http::header::CONTENT_DISPOSITION, val);
        }
    }

    // Cross-Origin pour permettre aux lecteurs JS de charger le fichier
    headers.insert(
        axum::http::header::ACCESS_CONTROL_ALLOW_ORIGIN,
        axum::http::HeaderValue::from_static("*"),
    );

    (
        axum::http::StatusCode::OK,
        headers,
        axum::body::Body::from(served.data),
    )
        .into_response()
}

// --- T037 : Handler GET /account ---

async fn account_page(
    State(state): State<AppState>,
    cookies: Cookies,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    let template = AccountTemplate {
        current_user: Some(user.clone()),
        username: user.username,
        email: user.email,
        is_admin: user.is_admin,
        created_at: user.created_at.format("%d/%m/%Y %H:%M").to_string(),
        rgpd_consent_at: user.rgpd_consent_at.map(|dt| dt.format("%d/%m/%Y %H:%M").to_string()),
    };

    Html(template.render().unwrap_or_else(|e| format!("Erreur template: {e}")))
        .into_response()
}

// --- T038 : Handler POST /account/delete ---

async fn account_delete(
    State(state): State<AppState>,
    cookies: Cookies,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Supprimer l'utilisateur (ON DELETE CASCADE s'occupe des permissions et reading_progress)
    if let Err(e) = state.db.delete_user(user.id) {
        tracing::error!("Erreur suppression utilisateur: {e}");
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            "Erreur interne lors de la suppression",
        )
            .into_response();
    }

    // Supprimer la session
    if let Some(c) = cookies.get(SESSION_COOKIE_NAME) {
        let token = c.value().to_string();
        state.sessions.destroy_session(&token);
    }
    cookies.remove(
        Cookie::build((SESSION_COOKIE_NAME, ""))
            .path("/")
            .http_only(true)
            .same_site(tower_cookies::cookie::SameSite::Lax)
            .max_age(tower_cookies::cookie::time::Duration::seconds(0))
            .into(),
    );

    // Rediriger vers /login avec un message
    Redirect::to("/login?msg=account_deleted").into_response()
}

// --- T038b : Handler POST /account/password ---

#[derive(Deserialize)]
struct ChangePasswordRequest {
    current_password: String,
    new_password: String,
}

async fn account_change_password(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<ChangePasswordRequest>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Vérifier le mot de passe actuel (re-auth obligatoire)
    if !auth::verify_password(&req.current_password, &user.password_hash).unwrap_or(false) {
        return (
            axum::http::StatusCode::UNAUTHORIZED,
            Json(AuthResponse {
                success: false,
                message: "Mot de passe actuel incorrect".into(),
                redirect: None,
            }),
        )
            .into_response();
    }

    // Validation du nouveau mot de passe
    if let Err(e) = validation::validate_password(&req.new_password) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(AuthResponse {
                success: false,
                message: e.message,
                redirect: None,
            }),
        )
            .into_response();
    }

    // Hacher et mettre à jour
    let new_hash = match auth::hash_password(&req.new_password, &state.config.auth) {
        Ok(h) => h,
        Err(e) => {
            tracing::error!("Erreur hash nouveau mot de passe: {e}");
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(AuthResponse {
                    success: false,
                    message: "Erreur interne".into(),
                    redirect: None,
                }),
            )
                .into_response();
        }
    };

    let mut updated = user.clone();
    updated.password_hash = new_hash;
    updated.updated_at = chrono::Utc::now();
    if let Err(e) = state.db.update_user(&updated) {
        tracing::error!("Erreur update_user (mot de passe): {e}");
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(AuthResponse {
                success: false,
                message: "Erreur interne".into(),
                redirect: None,
            }),
        )
            .into_response();
    }

    // Sécurité : invalider les autres sessions de l'utilisateur,
    // on garde la session courante pour éviter une déconnexion surprise.
    if let Some(c) = cookies.get(SESSION_COOKIE_NAME) {
        state.sessions.destroy_other_sessions(user.id, c.value());
    }

    Json(AuthResponse {
        success: true,
        message: "Mot de passe changé avec succès".into(),
        redirect: Some("/account".into()),
    })
    .into_response()
}

// --- Handlers settings admin (délai de scan) ---

#[derive(serde::Serialize)]
struct AdminSettings {
    scan_interval_hours: f64,
}

async fn get_admin_settings(
    State(state): State<AppState>,
    cookies: Cookies,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    if !user.is_admin {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }

    let secs = current_scan_interval(&state);
    let autofix = state.db.get_setting("epub_autofix").ok().flatten().as_deref() == Some("1");
    Json(serde_json::json!({"scan_interval_hours": (secs as f64 / 3600.0 * 100.0).round() / 100.0, "epub_autofix": autofix})).into_response()
}

#[derive(Deserialize)]
struct SetScanIntervalRequest {
    scan_interval_hours: f64,
}

async fn set_admin_settings(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<SetScanIntervalRequest>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    if !user.is_admin {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }

    // Bornes : 1 minute (0.0167h) à 7 jours
    let secs = (req.scan_interval_hours * 3600.0).round() as u64;
    if secs < 60 || secs > 7 * 24 * 3600 {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"status": "error", "message": "Intervalle invalide (1 minute à 7 jours)"})),
        )
            .into_response();
    }

    if let Err(e) = state.db.set_setting("scan_interval_seconds", &secs.to_string()) {
        tracing::error!("Écriture setting scan_interval_seconds: {e}");
        return (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"status": "error", "message": "Erreur interne"})),
        )
            .into_response();
    }

    tracing::info!("Intervalle de scan réglé à {:.2}h par {}", req.scan_interval_hours, user.username);
    Json(serde_json::json!({"status": "ok", "message": format!("Intervalle de scan réglé à {:.2} h (effectif au prochain cycle)", req.scan_interval_hours)})).into_response()
}

/// Déclenche un scan immédiat (flag relu par la boucle de scan, en plus du timer).
async fn rescan_now(
    State(state): State<AppState>,
    cookies: Cookies,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    if !user.is_admin {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    state.rescan_notify.notify_waiters();
    tracing::info!("Scan manuel demandé par {}", user.username);
    Json(serde_json::json!({"status": "ok", "message": "Scan lancé — le rapport apparaît dans les logs du conteneur"})).into_response()
}

// --- Réparation EPUB (admin) ---

async fn get_epub_issues(State(state): State<AppState>, cookies: Cookies) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    if !user.is_admin {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    let raw = state.db.get_setting("epub_issues").ok().flatten().unwrap_or_else(|| "[]".into());
    let issues: serde_json::Value = serde_json::from_str(&raw).unwrap_or(serde_json::json!([]));
    Json(issues).into_response()
}

#[derive(Deserialize)]
struct EpubFixRequest {
    path: String,
}

async fn fix_epub_file(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<EpubFixRequest>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    if !user.is_admin {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }

    // Anti path-traversal
    let root = &state.config.library.root;
    let full = root.join(&req.path);
    let canonical = match full.canonicalize() {
        Ok(c) => c,
        Err(_) => return (axum::http::StatusCode::NOT_FOUND, "fichier introuvable").into_response(),
    };
    if !canonical.starts_with(root.canonicalize().unwrap_or_default()) {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }

    match crate::metadata::epubfix::fix_epub(&canonical, root, &root.join(".fix-backups")) {
        Ok((fixed, remaining)) => {
            Json(serde_json::json!({
                "status": "ok",
                "message": format!("{} entrée(s) réparée(s), {} problème(s) restant(s)", fixed, remaining.len()),
                "remaining": remaining.len(),
            }))
            .into_response()
        }
        Err(e) => (
            axum::http::StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({"status": "error", "message": e})),
        )
            .into_response(),
    }
}

#[derive(Deserialize)]
struct EpubAutofixRequest {
    enabled: bool,
}

async fn set_epub_autofix(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<EpubAutofixRequest>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };
    if !user.is_admin {
        return axum::http::StatusCode::FORBIDDEN.into_response();
    }
    let val = if req.enabled { "1" } else { "0" };
    if let Err(e) = state.db.set_setting("epub_autofix", val) {
        tracing::error!("Écriture setting epub_autofix: {e}");
        return axum::http::StatusCode::INTERNAL_SERVER_ERROR.into_response();
    }
    tracing::info!("EPUB auto-fix {} par {}", if req.enabled { "activé" } else { "désactivé" }, user.username);
    Json(serde_json::json!({"status": "ok", "message": if req.enabled { "Réparation automatique activée (au prochain scan)" } else { "Réparation automatique désactivée" }})).into_response()
}

/// Intervalle de scan effectif (setting BD ou défaut config).
fn current_scan_interval(state: &AppState) -> u64 {
    let default = crate::metadata::parse_duration(&state.config.library.scan_interval)
        .map(|d| d.as_secs())
        .unwrap_or(15 * 60)
        .max(60);
    match state.db.get_setting("scan_interval_seconds") {
        Ok(Some(v)) => v.parse::<u64>().ok().filter(|s| *s >= 60).unwrap_or(default),
        _ => default,
    }
}

// --- T041 : Handler GET /admin ---

async fn admin_page(
    State(state): State<AppState>,
    cookies: Cookies,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Réservé aux admins
    if !user.is_admin {
        return (
            axum::http::StatusCode::FORBIDDEN,
            Html(
                ErrorTemplate {
                    current_user: Some(user),
                    status_code: 403,
                    message: "Accès réservé aux administrateurs".to_string(),
                }
                .render()
                .unwrap_or_else(|e| format!("Erreur template: {e}")),
            ),
        )
            .into_response();
    }

    // Récupérer tous les utilisateurs avec leurs permissions
    let users = match state.db.list_users() {
        Ok(u) => u,
        Err(e) => {
            tracing::error!("Erreur list_users: {e}");
            return (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Html(
                    ErrorTemplate {
                        current_user: Some(user),
                        status_code: 500,
                        message: "Erreur interne".to_string(),
                    }
                    .render()
                    .unwrap_or_else(|e| format!("Erreur template: {e}")),
                ),
            )
                .into_response();
        }
    };

    let admin_entries: Vec<AdminUserEntry> = users
        .iter()
        .map(|u| {
            let perms = state.db.list_permissions(u.id).unwrap_or_default();
            AdminUserEntry {
                id: u.id,
                username: u.username.clone(),
                email: u.email.clone(),
                is_admin: u.is_admin,
                created_at: u.created_at.format("%d/%m/%Y %H:%M").to_string(),
                permissions: perms,
            }
        })
        .collect();

    let template = AdminTemplate {
        current_user: Some(user),
        users: admin_entries,
    };

    Html(template.render().unwrap_or_else(|e| format!("Erreur template: {e}")))
        .into_response()
}

// --- T045 : Handler POST /api/admin/permissions ---

/// Body pour la création/modification d'une permission.
#[derive(Deserialize)]
struct CreatePermissionRequest {
    user_id: i64,
    path: String,
    can_read: bool,
    can_write: bool,
}

/// Vérifie qu'un path est un chemin relatif valide (pas de `..`, pas d'absolu).
fn validate_permission_path(path: &str) -> Result<(), String> {
    if path.is_empty() {
        return Err("Le path ne peut pas être vide".to_string());
    }
    // Pas de chemin absolu (commençant par / sur Unix ou par une lettre: sur Windows)
    if path.starts_with('/') {
        // Accepté : on normalisera. Mais on refuse les chemins qui remontent
    }
    // Pas de `..` dans le path (sécurité : pas de traversal)
    if path.contains("..") {
        return Err("Le path ne peut pas contenir '..'".to_string());
    }
    Ok(())
}

async fn create_permission(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<CreatePermissionRequest>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Réservé aux admins
    if !user.is_admin {
        return (
            axum::http::StatusCode::FORBIDDEN,
            Json(serde_json::json!({"status": "error", "message": "Accès réservé aux administrateurs"})),
        )
            .into_response();
    }

    // Valider le path
    if let Err(msg) = validate_permission_path(&req.path) {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"status": "error", "message": msg})),
        )
            .into_response();
    }

    // Vérifier que l'utilisateur cible existe
    if state.db.get_user(req.user_id).unwrap_or(None).is_none() {
        return (
            axum::http::StatusCode::BAD_REQUEST,
            Json(serde_json::json!({"status": "error", "message": "Utilisateur cible introuvable"})),
        )
            .into_response();
    }

    // Créer ou mettre à jour la permission (upsert via ON CONFLICT)
    let perm = crate::models::Permission {
        id: 0,
        user_id: req.user_id,
        path: std::path::PathBuf::from(&req.path),
        can_read: req.can_read,
        can_write: req.can_write,
        can_delete: false,
    };

    match state.db.create_permission(&perm) {
        Ok(()) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => {
            tracing::error!("Erreur création permission: {e}");
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"status": "error", "message": "Erreur interne"})),
            )
                .into_response()
        }
    }
}

// --- T046 : Handler DELETE /api/admin/permissions/:id ---

/// Extracteur de path param pour l'ID de permission.
#[derive(Deserialize)]
struct PermissionIdParam {
    id: i64,
}

async fn delete_permission(
    State(state): State<AppState>,
    cookies: Cookies,
    axum::extract::Path(param): axum::extract::Path<PermissionIdParam>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Réservé aux admins
    if !user.is_admin {
        return (
            axum::http::StatusCode::FORBIDDEN,
            Json(serde_json::json!({"status": "error", "message": "Accès réservé aux administrateurs"})),
        )
            .into_response();
    }

    // Vérifier que la permission existe
    if state.db.get_permission(param.id).unwrap_or(None).is_none() {
        return (
            axum::http::StatusCode::NOT_FOUND,
            Json(serde_json::json!({"status": "error", "message": "Permission introuvable"})),
        )
            .into_response();
    }

    match state.db.delete_permission(param.id) {
        Ok(()) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => {
            tracing::error!("Erreur suppression permission: {e}");
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"status": "error", "message": "Erreur interne"})),
            )
                .into_response()
        }
    }
}

// --- T047 : Handler GET /api/admin/permissions/:user_id ---

/// Extracteur de path param pour le user_id.
#[derive(Deserialize)]
struct UserIdParam {
    user_id: i64,
}

/// Permission serializable pour la réponse JSON.
#[derive(Serialize)]
struct PermissionJson {
    id: i64,
    path: String,
    can_read: bool,
    can_write: bool,
}

async fn list_user_permissions(
    State(state): State<AppState>,
    cookies: Cookies,
    axum::extract::Path(param): axum::extract::Path<UserIdParam>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Réservé aux admins
    if !user.is_admin {
        return (
            axum::http::StatusCode::FORBIDDEN,
            Json(serde_json::json!({"status": "error", "message": "Accès réservé aux administrateurs"})),
        )
            .into_response();
    }

    match state.db.list_permissions(param.user_id) {
        Ok(perms) => {
            let result: Vec<PermissionJson> = perms
                .iter()
                .map(|p| PermissionJson {
                    id: p.id,
                    path: p.path.to_string_lossy().to_string(),
                    can_read: p.can_read,
                    can_write: p.can_write,
                })
                .collect();
            Json(result).into_response()
        }
        Err(e) => {
            tracing::error!("Erreur list_permissions: {e}");
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"status": "error", "message": "Erreur interne"})),
            )
                .into_response()
        }
    }
}

// --- T055 : Handler GET /search ---

/// Paramètres de query pour /search.
#[derive(Deserialize)]
struct SearchQuery {
    #[serde(default)]
    q: Option<String>,
    page: Option<usize>,
}

/// GET /search?q=...&page=... — Page de recherche avec pagination.
async fn search_page(
    State(state): State<AppState>,
    cookies: Cookies,
    Query(query): Query<SearchQuery>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    let q = query.q.unwrap_or_default();
    let page = query.page.unwrap_or(1).max(1);
    const PER_PAGE: usize = 20;

    let permissions = state.db.list_permissions(user.id).unwrap_or_default();

    let all_results = if q.trim().is_empty() {
        vec![]
    } else {
        match crate::search::search(
            &q,
            state.db.as_ref(),
            &state.config.library.root,
            &permissions,
            user.is_admin,
        ) {
            Ok(r) => r,
            Err(e) => {
                tracing::error!("Erreur recherche: {e}");
                vec![]
            }
        }
    };

    let total_results = all_results.len();
    let total_pages = (total_results + PER_PAGE - 1) / PER_PAGE;
    let current_page = page.min(total_pages.max(1));

    // Paginer les résultats
    let start = (current_page - 1) * PER_PAGE;
    let end = (start + PER_PAGE).min(total_results);
    let paged_results = if start < total_results {
        &all_results[start..end]
    } else {
        &all_results[..0]
    };

    // Convertir les SearchResult en SearchEntry pour le template
    let entries: Vec<SearchEntry> = paged_results
        .iter()
        .map(|r| {
            let title = r
                .title
                .clone()
                .unwrap_or_else(|| {
                    r.file_path
                        .rsplit('/')
                        .next()
                        .unwrap_or(&r.file_path)
                        .to_string()
                });
            let parent_path = r
                .file_path
                .rsplit_once('/')
                .map(|(parent, _)| parent.to_string())
                .unwrap_or_default();

            let icon = match r.format.as_deref() {
                Some("epub") => "📕",
                Some("pdf") => "📄",
                Some("comic") => "🎒",
                Some("txt") => "📃",
                Some("mobi") => "📖",
                _ => "❓",
            }
            .to_string();

            SearchEntry {
                file_path: r.file_path.clone(),
                title,
                author: r.author.clone(),
                parent_path,
                format: r.format.clone().unwrap_or_default(),
                icon,
                has_cover: r.has_cover,
            }
        })
        .collect();

    let template = SearchTemplate {
        current_user: Some(user),
        query: q,
        results: entries,
        current_page,
        total_pages,
        total_results,
    };

    Html(template.render().unwrap_or_else(|e| format!("Erreur template: {e}")))
        .into_response()
}

// --- T056 : Handler GET /api/metadata ---

/// Paramètres de query pour /api/metadata et /api/cover.
#[derive(Deserialize)]
struct MetadataQuery {
    file: String,
}

/// GET /api/metadata?file=... — Retourne les métadonnées d'un fichier en JSON.
async fn get_metadata(
    State(state): State<AppState>,
    cookies: Cookies,
    Query(query): Query<MetadataQuery>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Vérifier les permissions
    if let Err(resp) = check_user_permission(&state, &user, &query.file) {
        return resp;
    }

    let path_buf = std::path::PathBuf::from(&query.file);

    // 1. Cache en mémoire
    if let Some(m) = state.metadata_cache.get(&path_buf) {
        let cover_url = if m.cover_path.is_some() {
            Some(format!("/api/cover?file={}", urlencoding::encode(&query.file)))
        } else {
            None
        };

        return Json(serde_json::json!({
            "title": m.title,
            "author": m.author,
            "description": m.description,
            "cover_url": cover_url,
        }))
        .into_response();
    }

    // 2. Cache DB
    let metadata = state
        .db
        .get_metadata(&path_buf)
        .ok()
        .flatten();

    // 3. Extraction à la volée si pas en cache
    let metadata = match metadata {
        Some(m) => {
            // Mettre en cache mémoire
            state.metadata_cache.put(path_buf.clone(), m.clone());
            Some(m)
        }
        None => {
            let full_path = state.config.library.root.join(&query.file);
            if !full_path.exists() {
                return (
                    axum::http::StatusCode::NOT_FOUND,
                    Json(serde_json::json!({"error": "Fichier introuvable"})),
                )
                    .into_response();
            }

            match crate::metadata::extract_metadata(&full_path) {
                Ok(mut m) => {
                    m.file_path = path_buf.clone();
                    if let Err(e) = state.db.set_metadata(&m) {
                        tracing::warn!("Erreur cache métadonnées DB: {e}");
                    }
                    state.metadata_cache.put(path_buf.clone(), m.clone());
                    Some(m)
                }
                Err(e) => {
                    tracing::warn!("Erreur extraction métadonnées pour {}: {e}", query.file);
                    None
                }
            }
        }
    };

    match metadata {
        Some(m) => {
            let cover_url = if m.cover_path.is_some() {
                Some(format!("/api/cover?file={}", urlencoding::encode(&query.file)))
            } else {
                None
            };
            Json(serde_json::json!({
                "title": m.title,
                "author": m.author,
                "description": m.description,
                "cover_url": cover_url,
            }))
            .into_response()
        }
        None => {
            // Pas de métadonnées — retourner juste le nom du fichier
            let name = query.file.rsplit('/').next().unwrap_or(&query.file);
            Json(serde_json::json!({
                "title": name,
                "author": null,
                "description": null,
                "cover_url": null,
            }))
            .into_response()
        }
    }
}

/// GET /api/cover?file=... — Sert l'image de couverture d'un fichier.
async fn get_cover(
    State(state): State<AppState>,
    cookies: Cookies,
    Query(query): Query<MetadataQuery>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Vérifier les permissions
    if let Err(resp) = check_user_permission(&state, &user, &query.file) {
        return resp;
    }

    // Récupérer les métadonnées pour trouver le chemin de la couverture
    let metadata = state
        .db
        .get_metadata(&std::path::PathBuf::from(&query.file))
        .ok()
        .flatten();

    let cover_path = match metadata.and_then(|m| m.cover_path) {
        Some(p) => Some(p),
        None => {
            // Pas de couverture en cache — tenter une extraction à la volée
            let full_path = state.config.library.root.join(&query.file);
            if !full_path.exists() {
                return (axum::http::StatusCode::NOT_FOUND, "Pas de couverture").into_response();
            }

            match crate::metadata::extract_metadata(&full_path) {
                Ok(m) => m.cover_path,
                Err(_) => None,
            }
        }
    };

    match cover_path {
        Some(path) if path.exists() => {
            // Lire l'image
            let data = match std::fs::read(&path) {
                Ok(d) => d,
                Err(e) => {
                    tracing::error!("Erreur lecture couverture {}: {e}", path.display());
                    return (axum::http::StatusCode::INTERNAL_SERVER_ERROR, "Erreur interne")
                        .into_response();
                }
            };

            // Détecter le content-type
            let content_type = match path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase())
                .as_deref()
            {
                Some("png") => "image/png",
                Some("jpg") | Some("jpeg") => "image/jpeg",
                Some("gif") => "image/gif",
                Some("webp") => "image/webp",
                Some("svg") => "image/svg+xml",
                _ => "image/png",
            };

            let mut headers = axum::http::HeaderMap::new();
            headers.insert(
                axum::http::header::CONTENT_TYPE,
                axum::http::HeaderValue::from_static(content_type),
            );
            headers.insert(
                axum::http::header::CACHE_CONTROL,
                axum::http::HeaderValue::from_static("public, max-age=86400"),
            );

            (
                axum::http::StatusCode::OK,
                headers,
                axum::body::Body::from(data),
            )
                .into_response()
        }
        _ => (axum::http::StatusCode::NOT_FOUND, "Pas de couverture").into_response(),
    }
}

// =============================================================================
// T061-T064 : Upload et gestion de fichiers
// =============================================================================

/// Vérifie que l'utilisateur a le droit d'écriture sur un path.
/// Retourne `Ok(())` si autorisé, sinon `Err(Response)` avec le code HTTP approprié.
fn check_write_access(state: &AppState, user: &User, path: &str) -> Result<(), Response> {
    let permissions = state.db.list_permissions(user.id).unwrap_or_default();
    let check_path = if path.trim().is_empty() {
        "/"
    } else {
        path
    };
    if !files::check_write_permission(check_path, &permissions, user.is_admin) {
        return Err(
            (
                axum::http::StatusCode::FORBIDDEN,
                Json(serde_json::json!({
                    "status": "error",
                    "message": "Vous n'avez pas les droits d'écriture sur ce dossier"
                })),
            )
                .into_response(),
        );
    }
    Ok(())
}

// --- T061 : Handler POST /api/upload ---

/// Taille maximale d'upload par défaut (100 MB).
const MAX_UPLOAD_SIZE: usize = 100 * 1024 * 1024;

/// POST /api/upload — Téléverse un fichier via multipart form.
///
/// Champs attendus :
/// - `file` : le fichier à téléverser
/// - `dest_dir` : le dossier de destination (relatif à la racine)
async fn upload_handler(
    State(state): State<AppState>,
    cookies: Cookies,
    mut multipart: Multipart,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    let mut file_data: Option<Vec<u8>> = None;
    let mut file_name: Option<String> = None;
    let mut dest_dir: Option<String> = None;

    // Lire les parties du multipart form
    while let Ok(Some(field)) = multipart.next_field().await {
        let name = field.name().unwrap_or("").to_string();

        match name.as_str() {
            "file" => {
                // Récupérer le nom du fichier depuis les headers
                let filename = field
                    .file_name()
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "unnamed".to_string());

                // Lire les données du fichier
                let data = match field.bytes().await {
                    Ok(bytes) => bytes.to_vec(),
                    Err(e) => {
                        tracing::error!("Erreur lecture multipart: {e}");
                        return (
                            axum::http::StatusCode::BAD_REQUEST,
                            Json(serde_json::json!({
                                "status": "error",
                                "message": "Erreur lors de la lecture du fichier"
                            })),
                        )
                            .into_response();
                    }
                };

                file_data = Some(data);
                file_name = Some(filename);
            }
            "dest_dir" => {
                let value = match field.text().await {
                    Ok(text) => text,
                    Err(e) => {
                        tracing::error!("Erreur lecture dest_dir: {e}");
                        return (
                            axum::http::StatusCode::BAD_REQUEST,
                            Json(serde_json::json!({
                                "status": "error",
                                "message": "Erreur lors de la lecture de dest_dir"
                            })),
                        )
                            .into_response();
                    }
                };
                dest_dir = Some(value);
            }
            _ => {
                // Champ inconnu — on l'ignore
                let _ = field.bytes().await;
            }
        }
    }

    // Valider la présence du fichier
    let data = match file_data {
        Some(d) if !d.is_empty() => d,
        _ => {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "status": "error",
                    "message": "Aucun fichier fourni"
                })),
            )
                .into_response();
        }
    };

    let filename = match file_name {
        Some(ref n) if !n.is_empty() => n.clone(),
        _ => {
            return (
                axum::http::StatusCode::BAD_REQUEST,
                Json(serde_json::json!({
                    "status": "error",
                    "message": "Nom de fichier manquant"
                })),
            )
                .into_response();
        }
    };

    let dest = dest_dir.unwrap_or_default();

    // Vérifier les permissions d'écriture
    if let Err(resp) = check_write_access(&state, &user, &dest) {
        return resp;
    }

    // Vérifier la taille du fichier
    if data.len() > MAX_UPLOAD_SIZE {
        return (
            axum::http::StatusCode::PAYLOAD_TOO_LARGE,
            Json(serde_json::json!({
                "status": "error",
                "message": format!("Fichier trop volumineux: {} octets (max {})", data.len(), MAX_UPLOAD_SIZE)
            })),
        )
            .into_response();
    }

    // Appeler la fonction d'upload
    match upload::upload_file_with_limit(
        &state.config.library.root,
        &dest,
        &filename,
        &data,
        MAX_UPLOAD_SIZE,
    ) {
        Ok(()) => {
            // Calculer le chemin relatif final du fichier uploadé
            let final_name = if dest.trim().is_empty() {
                filename.clone()
            } else {
                format!("{}/{}", dest.trim_start_matches('/').trim_end_matches('/'), filename)
            };
            Json(serde_json::json!({
                "status": "ok",
                "path": final_name
            }))
            .into_response()
        }
        Err(e) => {
            let code = axum::http::StatusCode::from_u16(e.status_code())
                .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
            (code, Json(serde_json::json!({
                "status": "error",
                "message": e.to_string()
            })))
                .into_response()
        }
    }
}

// --- T062 : Handler POST /api/mkdir ---

#[derive(Deserialize)]
struct MkdirRequest {
    parent: String,
    name: String,
}

/// POST /api/mkdir — Crée un nouveau dossier.
async fn mkdir_handler(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<MkdirRequest>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Vérifier les permissions d'écriture sur le dossier parent
    if let Err(resp) = check_write_access(&state, &user, &req.parent) {
        return resp;
    }

    match upload::create_directory(&state.config.library.root, &req.parent, &req.name) {
        Ok(()) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => {
            let code = axum::http::StatusCode::from_u16(e.status_code())
                .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
            (code, Json(serde_json::json!({
                "status": "error",
                "message": e.to_string()
            })))
                .into_response()
        }
    }
}

// --- T063 : Handler POST /api/rename ---

#[derive(Deserialize)]
struct RenameRequest {
    path: String,
    new_name: String,
}

/// POST /api/rename — Renomme un fichier ou dossier.
async fn rename_handler(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<RenameRequest>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Vérifier les permissions d'écriture sur le dossier parent du fichier
    let parent = upload::parent_path(&req.path);
    if let Err(resp) = check_write_access(&state, &user, &parent) {
        return resp;
    }

    match upload::rename_entry(&state.config.library.root, &req.path, &req.new_name) {
        Ok(()) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => {
            let code = axum::http::StatusCode::from_u16(e.status_code())
                .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
            (code, Json(serde_json::json!({
                "status": "error",
                "message": e.to_string()
            })))
                .into_response()
        }
    }
}

// --- T064 : Handler POST /api/move ---

#[derive(Deserialize)]
struct MoveRequest {
    src: String,
    dest_dir: String,
}

/// POST /api/move — Déplace un fichier ou dossier.
async fn move_handler(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<MoveRequest>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Vérifier les permissions d'écriture sur le dossier source
    let src_parent = upload::parent_path(&req.src);
    if let Err(resp) = check_write_access(&state, &user, &src_parent) {
        return resp;
    }

    // Vérifier les permissions d'écriture sur le dossier destination
    if let Err(resp) = check_write_access(&state, &user, &req.dest_dir) {
        return resp;
    }

    match upload::move_entry(&state.config.library.root, &req.src, &req.dest_dir) {
        Ok(()) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => {
            let code = axum::http::StatusCode::from_u16(e.status_code())
                .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
            (code, Json(serde_json::json!({
                "status": "error",
                "message": e.to_string()
            })))
                .into_response()
        }
    }
}

// --- Handler POST /api/delete ---

#[derive(Deserialize)]
struct DeleteRequest {
    path: String,
}

/// POST /api/delete — Supprime un fichier ou dossier.
async fn delete_handler(
    State(state): State<AppState>,
    cookies: Cookies,
    Json(req): Json<DeleteRequest>,
) -> Response {
    let user = match get_current_user(&state, &cookies) {
        Ok(u) => u,
        Err(resp) => return resp,
    };

    // Vérifier les permissions d'écriture sur le dossier parent
    let parent = upload::parent_path(&req.path);
    if let Err(resp) = check_write_access(&state, &user, &parent) {
        return resp;
    }

    match upload::delete_entry(&state.config.library.root, &req.path) {
        Ok(()) => Json(serde_json::json!({"status": "ok"})).into_response(),
        Err(e) => {
            let code = axum::http::StatusCode::from_u16(e.status_code())
                .unwrap_or(axum::http::StatusCode::INTERNAL_SERVER_ERROR);
            (code, Json(serde_json::json!({
                "status": "error",
                "message": e.to_string()
            })))
                .into_response()
        }
    }
}