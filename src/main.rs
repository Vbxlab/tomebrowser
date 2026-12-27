// Allocateur : jemalloc rend la RAM des pointes mémoire (gros PDF/EPUB) que
// glibc retient par fragmentation.
#[cfg(unix)]
#[global_allocator]
static GLOBAL_ALLOCATOR: jemallocator::Jemalloc = jemallocator::Jemalloc;

use tomebrowser::api;
use tomebrowser::auth::SessionStore;
use tomebrowser::config::Config;
use tomebrowser::db::Database;
use tomebrowser::security::RateLimiter;
use tomebrowser::api::MetadataCache;
use axum::routing::get;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let config = Config::load();
    tracing::info!(
        "TomeBrowser démarré sur {}:{}",
        config.server.host,
        config.server.port
    );

    // T015 — Sélection du backend DB
    let database: Arc<dyn Database> = init_database(&config);

    // T013 — Migrations
    if let Err(e) = database.run_migrations() {
        tracing::error!("Échec des migrations: {e}");
        panic!("impossible d'initialiser la base de données");
    }

    // T019 — Admin initial au premier lancement
    init_admin_if_needed(&database, &config);

    // T053 — Scan initial de la bibliothèque + scan périodique
    let scan_db = database.clone();
    let scan_root = config.library.root.clone();
    let scan_interval = config.library.scan_interval.clone();
    let rescan_notify = std::sync::Arc::new(tokio::sync::Notify::new());
    let loop_notify = rescan_notify.clone();
    tokio::spawn(async move {
        tracing::info!("Scan initial de la bibliothèque: {}", scan_root.display());
        match tomebrowser::metadata::scan_library(&scan_root, scan_db.as_ref()) {
            Ok(report) => {
                tracing::info!(
                    "Scan initial terminé: {} fichiers, {} métadonnées, {} erreurs",
                    report.files_scanned,
                    report.metadata_extracted,
                    report.errors.len()
                );
            }
            Err(e) => {
                tracing::error!("Erreur scan initial: {e}");
            }
        }

        // Scan périodique — intervalle modifiable à chaud
        // (clé `scan_interval_seconds` dans la table settings, réglée depuis l'admin)
        let default_interval = tomebrowser::metadata::parse_duration(&scan_interval)
            .unwrap_or(std::time::Duration::from_secs(15 * 60))
            .as_secs();
        let min_interval = 60u64; // garde-fou : jamais moins d'une minute

        loop {
            let mut interval = default_interval;
            match scan_db.get_setting("scan_interval_seconds") {
                Ok(Some(v)) => {
                    if let Ok(secs) = v.parse::<u64>() {
                        if secs >= min_interval {
                            interval = secs;
                        }
                    }
                }
                Ok(None) => {}
                Err(e) => tracing::warn!("Lecture setting scan_interval_seconds: {e}"),
            }

            tokio::select! {
                _ = tokio::time::sleep(std::time::Duration::from_secs(interval)) => {},
                _ = loop_notify.notified() => {
                    tracing::info!("Scan immédiat déclenché manuellement (au lieu d'attendre {}s)", interval);
                }
            }

            tracing::info!("Scan périodique de la bibliothèque (toutes les {}s)...", interval);
            match tomebrowser::metadata::scan_library(&scan_root, scan_db.as_ref()) {
                Ok(report) => {
                    tracing::info!(
                        "Scan périodique terminé: {} fichiers, {} métadonnées, {} erreurs",
                        report.files_scanned,
                        report.metadata_extracted,
                        report.errors.len()
                    );
                }
                Err(e) => {
                    tracing::error!("Erreur scan périodique: {e}");
                }
            }

            // Le scan alloue des pointes mémoire (PDF/EPUB volumineux) que
            // glibc ne rend pas à l'OS ; on force la libération.
            unsafe { libc::malloc_trim(0) };
        }
    });

    // T016 — Serveur Axum
    let state = tomebrowser::api::AppState {
        db: database,
        config: Arc::new(config.clone()),
        sessions: Arc::new(SessionStore::new()),
        rate_limiter: Arc::new(RateLimiter::new(5, Duration::from_secs(60))),
        metadata_cache: Arc::new(MetadataCache::new()),
        rescan_notify,
    };

    let app = axum::Router::new()
        .route("/", get(root_redirect))
        .merge(api::router(state));

    let addr: SocketAddr = format!("{}:{}", config.server.host, config.server.port)
        .parse()
        .expect("adresse invalide");

    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("impossible de bind l'adresse");

    tracing::info!("Serveur en écoute sur {addr}");

    axum::serve(listener, app)
        .await
        .expect("erreur serveur");
}

/// T015 — Initialise le backend de base de données selon la config.
fn init_database(config: &Config) -> Arc<dyn Database> {
    let backend = config.database.backend.as_str();
    match backend {
        "sqlite" | "" => {
            #[cfg(feature = "db-sqlite")]
            {
                let path = config
                    .database
                    .sqlite
                    .as_ref()
                    .map(|c| c.path.clone())
                    .unwrap_or_else(|| std::path::PathBuf::from("./tomebrowser.db"));
                tracing::info!("Backend DB: SQLite ({})", path.display());
                let db = tomebrowser::db::sqlite::SqliteDb::open(&path)
                    .expect("impossible d'ouvrir la base SQLite");
                Arc::new(db)
            }
            #[cfg(not(feature = "db-sqlite"))]
            {
                panic!("Backend SQLite demandé mais la feature `db-sqlite` n'est pas compilée");
            }
        }
        "mariadb" => {
            #[cfg(feature = "db-mariadb")]
            {
                tracing::info!("Backend DB: MariaDB");
                let db = db::mariadb::MariaDb::new();
                Arc::new(db)
            }
            #[cfg(not(feature = "db-mariadb"))]
            {
                panic!("Backend MariaDB demandé mais la feature `db-mariadb` n'est pas compilée");
            }
        }
        "postgres" => {
            #[cfg(feature = "db-postgres")]
            {
                tracing::info!("Backend DB: PostgreSQL");
                let db = db::postgres::PostgresDb::new();
                Arc::new(db)
            }
            #[cfg(not(feature = "db-postgres"))]
            {
                panic!("Backend PostgreSQL demandé mais la feature `db-postgres` n'est pas compilée");
            }
        }
        other => {
            panic!("Backend de base de données inconnu: {other}");
        }
    }
}

/// T019 — Crée un admin initial s'il n'y a aucun utilisateur.
fn init_admin_if_needed(db: &Arc<dyn Database>, config: &Config) {
    match db.count_users() {
        Ok(0) => {
            tracing::warn!("Aucun utilisateur — création de l'admin initial...");

            let password = match &config.admin.password {
                Some(p) if !p.is_empty() => {
                    if let Err(e) = tomebrowser::validation::validate_password(p) {
                        tracing::error!("admin.password invalide: {}", e.message);
                        panic!("admin.password invalide (voir validation: {})", e.message);
                    }
                    p.clone()
                }
                _ => tomebrowser::auth::generate_password(24),
            };
            let password_hash = match tomebrowser::auth::hash_password(&password, &config.auth) {
                Ok(h) => h,
                Err(e) => {
                    tracing::error!("Impossible de hasher le mot de passe admin: {e}");
                    panic!("initialisation admin échouée");
                }
            };

            let now = chrono::Utc::now();
            let admin = tomebrowser::models::User {
                id: 0,
                username: "admin".to_string(),
                email: "admin@localhost".to_string(),
                password_hash,
                is_admin: true,
                created_at: now,
                updated_at: now,
            };

            if let Err(e) = db.create_user(&admin) {
                tracing::error!("Erreur création admin: {e}");
                panic!("initialisation admin échouée");
            }

            tracing::warn!("========================================");
            tracing::warn!("Admin initial créé:");
            tracing::warn!("  Identifiant: admin");
            tracing::warn!("  Mot de passe: {}", password);
            tracing::warn!("  ⚠️ Changez ce mot de passe dès la première connexion !");
            tracing::warn!("========================================");
        }
        Ok(count) => {
            tracing::info!("{} utilisateur(s) déjà présent(s)", count);
        }
        Err(e) => {
            tracing::error!("Impossible de compter les utilisateurs: {e}");
            panic!("initialisation admin échouée");
        }
    }
}

/// Redirige vers /login ou /browse selon l'auth.
async fn root_redirect() -> axum::response::Redirect {
    // Pour l'instant, on redirige vers /login
    // TODO: vérifier le cookie de session pour rediriger vers /browse si connecté
    axum::response::Redirect::to("/login")
}