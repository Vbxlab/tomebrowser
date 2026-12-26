use crate::config::AuthConfig;
use argon2::{
    password_hash::{rand_core::OsRng, PasswordHash, PasswordHasher, PasswordVerifier, SaltString},
    Argon2,
};
use axum::{
    extract::FromRequestParts,
    http::{request::Parts, StatusCode},
    response::{IntoResponse, Response},
};
use rand::{distributions::Alphanumeric, Rng};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use tower_cookies::Cookies;

pub const SESSION_COOKIE_NAME: &str = "tomebrowser_session";

/// Erreur d'authentification.
#[derive(Debug)]
pub struct AuthError(pub String);

impl std::fmt::Display for AuthError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AuthError: {}", self.0)
    }
}

impl std::error::Error for AuthError {}

impl IntoResponse for AuthError {
    fn into_response(self) -> Response {
        (StatusCode::INTERNAL_SERVER_ERROR, self.0).into_response()
    }
}

/// Hache un mot de passe avec Argon2.
pub fn hash_password(password: &str, config: &AuthConfig) -> Result<String, AuthError> {
    let salt = SaltString::generate(&mut OsRng);
    let argon2 = Argon2::new(
        argon2::Algorithm::Argon2id,
        argon2::Version::V0x13,
        argon2::Params::new(
            config.argon2_memory_kib,
            config.argon2_iterations,
            config.argon2_parallelism,
            None,
        )
        .map_err(|e| AuthError(format!("paramètres Argon2 invalides: {e}")))?,
    );
    let hash = argon2
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| AuthError(format!("hashage Argon2 échoué: {e}")))?;
    Ok(hash.to_string())
}

/// Vérifie un mot de passe contre un hash Argon2.
pub fn verify_password(password: &str, hash: &str) -> Result<bool, AuthError> {
    let parsed = PasswordHash::new(hash)
        .map_err(|e| AuthError(format!("hash invalide: {e}")))?;
    Ok(Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok())
}

/// Générateur de tokens de session aléatoires.
pub fn generate_token() -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(48)
        .map(char::from)
        .collect()
}

/// Génère un mot de passe aléatoire (pour l'admin initial).
pub fn generate_password(len: usize) -> String {
    rand::thread_rng()
        .sample_iter(&Alphanumeric)
        .take(len)
        .map(char::from)
        .collect()
}

/// Store de sessions en mémoire (user_id par token).
pub struct SessionStore {
    sessions: Mutex<HashMap<String, i64>>,
}

impl SessionStore {
    pub fn new() -> Self {
        Self {
            sessions: Mutex::new(HashMap::new()),
        }
    }

    /// Crée une session et retourne le token.
    pub fn create_session(&self, user_id: i64) -> String {
        let token = generate_token();
        self.sessions.lock().unwrap().insert(token.clone(), user_id);
        token
    }

    /// Vérifie un token et retourne le user_id si valide.
    pub fn verify_session(&self, token: &str) -> Option<i64> {
        self.sessions.lock().unwrap().get(token).copied()
    }

    /// Détruit toutes les sessions d'un utilisateur sauf le token courant.
    pub fn destroy_other_sessions(&self, user_id: i64, keep_token: &str) {
        self.sessions
            .lock()
            .unwrap()
            .retain(|token, &mut uid| uid != user_id || token == keep_token);
    }

    /// Détruit une session.
    pub fn destroy_session(&self, token: &str) {
        self.sessions.lock().unwrap().remove(token);
    }
}

impl Default for SessionStore {
    fn default() -> Self {
        Self::new()
    }
}

/// Extracteur Axum : récupère l'user_id depuis le cookie de session.
pub struct AuthUser {
    pub user_id: Option<i64>,
}

impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
    Arc<SessionStore>: FromRequestParts<S, Rejection = Response>,
{
    type Rejection = Response;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let store = match Arc::<SessionStore>::from_request_parts(parts, state).await {
            Ok(s) => s,
            Err(resp) => return Err(resp),
        };

        let cookies = Cookies::from_request_parts(parts, state)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())?;

        let user_id = cookies
            .get(SESSION_COOKIE_NAME)
            .and_then(|c| Some(c.value().to_string()))
            .and_then(|token| store.verify_session(&token));

        Ok(AuthUser { user_id })
    }
}