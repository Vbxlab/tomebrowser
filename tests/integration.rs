//! T070 — Tests d'intégration E2E
//!
//! Teste le parcours complet de l'application avec une DB SQLite temporaire
//! et une bibliothèque de test sur le système de fichiers.

use axum::body::Body;
use axum::http::{Request, StatusCode};
use tower::ServiceExt;

use tomebrowser::api::{self, AppState};
use tomebrowser::auth::SessionStore;
use tomebrowser::config::Config;
use tomebrowser::db::{Database, sqlite::SqliteDb};
use tomebrowser::security::RateLimiter;
use tomebrowser::api::MetadataCache;

use argon2::PasswordHasher;
use std::sync::Arc;
use std::time::Duration;

/// Crée une AppState de test avec une DB SQLite en mémoire.
fn make_test_state(library_root: std::path::PathBuf) -> AppState {
    let db = SqliteDb::open_in_memory().expect("DB in-memory");
    db.run_migrations().expect("migrations");

    // Créer un admin de test
    let now = chrono::Utc::now();
    let password_hash = argon2::Argon2::default()
        .hash_password(
            b"testpassword",
            &argon2::password_hash::SaltString::generate(&mut argon2::password_hash::rand_core::OsRng),
        )
        .unwrap()
        .to_string();

    let admin = tomebrowser::models::User {
        id: 0,
        username: "admin".to_string(),
        email: "admin@test.com".to_string(),
        password_hash,
        is_admin: true,
        rgpd_consent_at: Some(now),
        created_at: now,
        updated_at: now,
    };
    db.create_user(&admin).expect("create admin");

    let mut config = Config::default();
    config.library.root = library_root;

    AppState {
        db: Arc::new(db),
        config: Arc::new(config),
        sessions: Arc::new(SessionStore::new()),
        rate_limiter: Arc::new(RateLimiter::new(5, Duration::from_secs(60))),
        metadata_cache: Arc::new(MetadataCache::new()),
    }
}

/// Crée une bibliothèque de test temporaire avec quelques fichiers.
fn make_test_library() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("tempdir");
    let root = dir.path();

    // Créer quelques dossiers et fichiers
    std::fs::create_dir_all(root.join("Sci-Fi/Asimov")).unwrap();
    std::fs::write(root.join("Sci-Fi/Asimov/Foundation.epub"), b"fake epub").unwrap();

    std::fs::create_dir_all(root.join("Fantasy/Tolkien")).unwrap();
    std::fs::write(root.join("Fantasy/Tolkien/Hobbit.epub"), b"fake epub 2").unwrap();

    std::fs::write(root.join("notes.txt"), b"some notes").unwrap();

    dir
}

#[tokio::test]
async fn test_health_check() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let response = app
        .oneshot(Request::builder().uri("/api/health").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_browse_without_auth_redirects() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let response = app
        .oneshot(Request::builder().uri("/browse").body(Body::empty()).unwrap())
        .await
        .unwrap();

    // /browse doit rediriger vers /login si non authentifié (303 See Other)
    assert_eq!(response.status(), StatusCode::SEE_OTHER);

    // Vérifier que la redirection va vers /login
    let location = response.headers().get("location");
    assert!(location.is_some(), "Expected location header for redirect");
    if let Some(loc) = location {
        let loc_str = loc.to_str().unwrap();
        assert!(loc_str.contains("/login"), "Expected redirect to /login, got: {}", loc_str);
    }
}

#[tokio::test]
async fn test_login_success() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let login_body = r#"{"username":"admin","password":"testpassword"}"#;
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header("Content-Type", "application/json")
                .header("X-Requested-With", "XMLHttpRequest")
                .body(Body::from(login_body))
                .unwrap(),
        )
        .await
        .unwrap();

    let status = response.status();
    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8_lossy(&body);
    assert_eq!(status, StatusCode::OK);

    assert!(text.contains("success"), "Expected success in response: {}", text);
}

#[tokio::test]
async fn test_login_wrong_password() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let login_body = r#"{"username":"admin","password":"wrongpassword"}"#;
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header("Content-Type", "application/json")
                .header("X-Requested-With", "XMLHttpRequest")
                .body(Body::from(login_body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn test_register_without_rgpd_rejected() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let register_body = r#"{"username":"newuser","email":"new@test.com","password":"password123","rgpd_consent":false}"#;
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/register")
                .header("Content-Type", "application/json")
                .header("X-Requested-With", "XMLHttpRequest")
                .body(Body::from(register_body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn test_register_with_rgpd_success() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let register_body = r#"{"username":"newuser","email":"new@test.com","password":"password123","rgpd_consent":true}"#;
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/register")
                .header("Content-Type", "application/json")
                .header("X-Requested-With", "XMLHttpRequest")
                .body(Body::from(register_body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("success"), "Expected success in response: {}", text);
}

#[tokio::test]
async fn test_csrf_protection_blocks_post_without_header() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let login_body = r#"{"username":"admin","password":"testpassword"}"#;
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header("Content-Type", "application/json")
                // PAS de header X-Requested-With
                .body(Body::from(login_body))
                .unwrap(),
        )
        .await
        .unwrap();

    // Doit être bloqué par le middleware CSRF
    assert_eq!(response.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn test_security_headers_present() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let response = app
        .oneshot(Request::builder().uri("/api/health").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response.headers().get("x-content-type-options"),
        Some(&axum::http::HeaderValue::from_static("nosniff"))
    );
    assert_eq!(
        response.headers().get("x-frame-options"),
        Some(&axum::http::HeaderValue::from_static("DENY"))
    );
    assert!(response.headers().get("content-security-policy").is_some());
    assert_eq!(
        response.headers().get("referrer-policy"),
        Some(&axum::http::HeaderValue::from_static("strict-origin-when-cross-origin"))
    );
}

#[tokio::test]
async fn test_privacy_page_accessible() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let response = app
        .oneshot(Request::builder().uri("/privacy").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("Politique de confidentialité"), "Expected privacy page");
    assert!(text.contains("RGPD"), "Expected RGPD mention");
}

#[tokio::test]
async fn test_login_page_accessible() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    let response = app
        .oneshot(Request::builder().uri("/login").body(Body::empty()).unwrap())
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);

    let body = axum::body::to_bytes(response.into_body(), 1024 * 1024).await.unwrap();
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("Connexion"), "Expected login page");
    assert!(text.contains("Inscription"), "Expected register tab");
}

#[tokio::test]
async fn test_rate_limiting_blocks_excess() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    // Faire 5 tentatives (max), puis une 6e qui doit être bloquée
    for i in 0..5 {
        let login_body = r#"{"username":"admin","password":"wrong"}"#;
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/login")
                    .header("Content-Type", "application/json")
                    .header("X-Requested-With", "XMLHttpRequest")
                    .header("X-Forwarded-For", "10.0.0.1")
                    .body(Body::from(login_body))
                    .unwrap(),
            )
            .await
            .unwrap();

        // Les 5 premières doivent passer (même si auth fails)
        assert_eq!(
            response.status(),
            StatusCode::UNAUTHORIZED,
            "Attempt {} should pass rate limit",
            i + 1
        );
    }

    // La 6e doit être rate-limited
    let login_body = r#"{"username":"admin","password":"wrong"}"#;
    let response = app
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header("Content-Type", "application/json")
                .header("X-Requested-With", "XMLHttpRequest")
                .header("X-Forwarded-For", "10.0.0.1")
                .body(Body::from(login_body))
                .unwrap(),
        )
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::TOO_MANY_REQUESTS);
}

#[tokio::test]
async fn test_router_has_all_expected_routes() {
    let lib = make_test_library();
    let state = make_test_state(lib.path().to_path_buf());
    let app = api::router(state);

    // Vérifier que les routes principales répondent (soit 200, soit redirect)
    let routes = vec![
        "/api/health",
        "/login",
        "/privacy",
    ];

    for route in routes {
        let response = app
            .clone()
            .oneshot(Request::builder().uri(route).body(Body::empty()).unwrap())
            .await
            .unwrap();

        assert_eq!(
            response.status(),
            StatusCode::OK,
            "Route {} should return 200",
            route
        );
    }
}