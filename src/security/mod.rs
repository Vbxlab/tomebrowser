//! T071 — Middlewares de sécurité : rate limiting, CSRF, headers de sécurité.

use axum::{
    body::Body,
    extract::State,
    http::{HeaderValue, Request, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
};
use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::api::AppState;

// --- Rate limiting ---

/// Store de rate limiting en mémoire : IP → timestamps des requêtes.
pub struct RateLimiter {
    /// IP → liste des instants de requêtes
    attempts: Mutex<HashMap<IpAddr, Vec<Instant>>>,
    /// Nombre maximum de tentatives
    max_attempts: usize,
    /// Fenêtre temporelle
    window: Duration,
}

impl RateLimiter {
    pub fn new(max_attempts: usize, window: Duration) -> Self {
        Self {
            attempts: Mutex::new(HashMap::new()),
            max_attempts,
            window,
        }
    }

    /// Vérifie si une IP peut faire une requête. Si oui, enregistre la tentative.
    /// Retourne `true` si autorisé, `false` si limité.
    pub fn check(&self, ip: &IpAddr) -> bool {
        let mut attempts = self.attempts.lock().unwrap();
        let now = Instant::now();
        let window = self.window;

        // Récupérer ou créer la liste des tentatives pour cette IP
        let entry = attempts.entry(*ip).or_insert_with(Vec::new);

        // Nettoyer les entrées expirées
        entry.retain(|t| now.duration_since(*t) < window);

        // Vérifier la limite
        if entry.len() >= self.max_attempts {
            return false;
        }

        // Enregistrer cette tentative
        entry.push(now);
        true
    }

    /// Nettoie toutes les entrées expirées (utile pour éviter une croissance illimitée).
    pub fn cleanup(&self) {
        let mut attempts = self.attempts.lock().unwrap();
        let now = Instant::now();
        let window = self.window;
        attempts.retain(|_, times| {
            times.retain(|t| now.duration_since(*t) < window);
            !times.is_empty()
        });
    }
}

/// Middleware de rate limiting pour login/register.
/// 5 tentatives par minute par IP.
pub async fn rate_limit_middleware(
    State(state): State<AppState>,
    request: Request<Body>,
    next: Next,
) -> Response {
    // Extraire l'IP du client depuis les headers X-Forwarded-For ou la connexion
    let ip = extract_client_ip(&request).unwrap_or(IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED));

    if !state.rate_limiter.check(&ip) {
        return Response::builder()
            .status(StatusCode::TOO_MANY_REQUESTS)
            .body(Body::from("Trop de tentatives. Réessayez dans une minute."))
            .unwrap_or_else(|_| {
                (StatusCode::TOO_MANY_REQUESTS, "Trop de tentatives").into_response()
            });
    }

    next.run(request).await
}

/// Extrait l'IP du client depuis X-Forwarded-For ou X-Real-IP.
fn extract_client_ip(request: &Request<Body>) -> Option<IpAddr> {
    // X-Forwarded-For: client, proxy1, proxy2
    if let Some(forwarded) = request.headers().get("x-forwarded-for") {
        if let Ok(value) = forwarded.to_str() {
            if let Some(first) = value.split(',').next() {
                if let Ok(ip) = first.trim().parse::<IpAddr>() {
                    return Some(ip);
                }
            }
        }
    }

    // X-Real-IP: client
    if let Some(real_ip) = request.headers().get("x-real-ip") {
        if let Ok(value) = real_ip.to_str() {
            if let Ok(ip) = value.trim().parse::<IpAddr>() {
                return Some(ip);
            }
        }
    }

    None
}

// --- CSRF protection ---

/// Middleware de protection CSRF : vérifie le header X-Requested-With sur les POST.
/// Les routes qui utilisent des formulaires HTML classiques (non-fetch) sont exemptées.
pub async fn csrf_middleware(
    request: Request<Body>,
    next: Next,
) -> Response {
    let method = request.method().clone();

    // Pour les requêtes POST qui modifient l'état, vérifier le header
    if method == "POST" {
        let path = request.uri().path();

        // Routes exemptées : formulaires HTML classiques (redirections, pas de JSON)
        const EXEMPTED: &[&str] = &["/logout", "/account/delete"];
        if EXEMPTED.contains(&path) {
            return next.run(request).await;
        }

        // Vérifier le header X-Requested-With sur les routes API
        let has_header = request
            .headers()
            .get("x-requested-with")
            .map(|v| v == HeaderValue::from_static("XMLHttpRequest"))
            .unwrap_or(false);

        if !has_header {
            return Response::builder()
                .status(StatusCode::FORBIDDEN)
                .body(Body::from("Requête non autorisée (CSRF check failed)"))
                .unwrap_or_else(|_| {
                    (StatusCode::FORBIDDEN, "CSRF check failed").into_response()
                });
        }
    }

    next.run(request).await
}

// --- Headers de sécurité ---

/// Middleware qui ajoute les headers de sécurité à toutes les réponses.
pub async fn security_headers_middleware(
    request: Request<Body>,
    next: Next,
) -> Response {
    let mut response = next.run(request).await;

    let headers = response.headers_mut();

    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );

    headers.insert(
        "x-frame-options",
        HeaderValue::from_static("DENY"),
    );

    headers.insert(
        "content-security-policy",
        HeaderValue::from_static(
            "default-src 'self'; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:;",
        ),
    );

    headers.insert(
        "referrer-policy",
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );

    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::Ipv4Addr;

    #[test]
    fn test_rate_limiter_allows_under_limit() {
        let limiter = RateLimiter::new(5, Duration::from_secs(60));
        let ip = IpAddr::V4(Ipv4Addr::new(127, 0, 0, 1));

        for _ in 0..5 {
            assert!(limiter.check(&ip));
        }
    }

    #[test]
    fn test_rate_limiter_blocks_over_limit() {
        let limiter = RateLimiter::new(5, Duration::from_secs(60));
        let ip = IpAddr::V4(Ipv4Addr::new(192, 168, 1, 1));

        for _ in 0..5 {
            assert!(limiter.check(&ip));
        }
        // La 6e doit être bloquée
        assert!(!limiter.check(&ip));
    }

    #[test]
    fn test_rate_limiter_different_ips_independent() {
        let limiter = RateLimiter::new(3, Duration::from_secs(60));
        let ip1 = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 1));
        let ip2 = IpAddr::V4(Ipv4Addr::new(10, 0, 0, 2));

        for _ in 0..3 {
            assert!(limiter.check(&ip1));
        }
        // ip2 n'est pas affectée par ip1
        assert!(limiter.check(&ip2));
    }

    #[test]
    fn test_rate_limiter_window_expiry() {
        let limiter = RateLimiter::new(3, Duration::from_millis(10));
        let ip = IpAddr::V4(Ipv4Addr::new(172, 16, 0, 1));

        for _ in 0..3 {
            assert!(limiter.check(&ip));
        }
        assert!(!limiter.check(&ip));

        // Attendre que la fenêtre expire
        std::thread::sleep(Duration::from_millis(15));

        // Maintenant ça doit passer à nouveau
        assert!(limiter.check(&ip));
    }

    #[test]
    fn test_rate_limiter_cleanup() {
        let limiter = RateLimiter::new(2, Duration::from_millis(10));
        let ip = IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8));

        limiter.check(&ip);
        limiter.check(&ip);

        std::thread::sleep(Duration::from_millis(15));
        limiter.cleanup();

        // Après cleanup, l'IP ne devrait plus être dans le store
        // et les nouvelles requêtes doivent passer
        assert!(limiter.check(&ip));
    }
}