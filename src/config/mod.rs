use serde::Deserialize;
use std::path::PathBuf;

#[derive(Debug, Clone, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub database: DatabaseConfig,
    #[serde(default)]
    pub library: LibraryConfig,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub admin: AdminConfig,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default = "default_host")]
    pub host: String,
}

fn default_port() -> u16 {
    8080
}
fn default_host() -> String {
    "0.0.0.0".to_string()
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: default_port(),
            host: default_host(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct DatabaseConfig {
    #[serde(default = "default_db_backend")]
    pub backend: String,
    #[serde(default)]
    pub sqlite: Option<SqliteConfig>,
    #[serde(default)]
    pub mariadb: Option<MariaDbConfig>,
    #[serde(default)]
    pub postgres: Option<PostgresConfig>,
}

fn default_db_backend() -> String {
    "sqlite".to_string()
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            backend: default_db_backend(),
            sqlite: None,
            mariadb: None,
            postgres: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SqliteConfig {
    pub path: PathBuf,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MariaDbConfig {
    pub host: String,
    pub port: u16,
    pub name: String,
    pub user: String,
    pub password: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PostgresConfig {
    pub host: String,
    pub port: u16,
    pub name: String,
    pub user: String,
    pub password: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LibraryConfig {
    #[serde(default = "default_library_root")]
    pub root: PathBuf,
    #[serde(default = "default_scan_interval")]
    pub scan_interval: String,
}

fn default_library_root() -> PathBuf {
    PathBuf::from("/data/books")
}
fn default_scan_interval() -> String {
    "15m".to_string()
}

impl Default for LibraryConfig {
    fn default() -> Self {
        Self {
            root: default_library_root(),
            scan_interval: default_scan_interval(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct AuthConfig {
    #[serde(default = "default_session_timeout")]
    pub session_timeout: String,
    #[serde(default = "default_argon2_memory")]
    pub argon2_memory_kib: u32,
    #[serde(default = "default_argon2_iterations")]
    pub argon2_iterations: u32,
    #[serde(default = "default_argon2_parallelism")]
    pub argon2_parallelism: u32,
}

fn default_session_timeout() -> String {
    "24h".to_string()
}
fn default_argon2_memory() -> u32 {
    19456
}
fn default_argon2_iterations() -> u32 {
    2
}
fn default_argon2_parallelism() -> u32 {
    1
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            session_timeout: default_session_timeout(),
            argon2_memory_kib: default_argon2_memory(),
            argon2_iterations: default_argon2_iterations(),
            argon2_parallelism: default_argon2_parallelism(),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct AdminConfig {
    /// Premier utilisateur créé automatiquement au premier lancement.
    /// Si `password` est défini, l'admin est créé avec ce mot de passe.
    /// Sinon un mot de passe aléatoire est généré et affiché dans les logs.
    pub password: Option<String>,
}

impl Config {
    pub fn load() -> Self {
        let config_path = std::path::Path::new("config.toml");
        if config_path.exists() {
            Self::load_from(config_path)
        } else {
            tracing::warn!("config.toml introuvable — utilisation des valeurs par défaut");
            Config::default()
        }
    }

    pub fn load_from<P: AsRef<std::path::Path>>(path: P) -> Self {
        let content = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("impossible de lire {}: {}", path.as_ref().display(), e));
        toml::from_str(&content)
            .unwrap_or_else(|e| panic!("config invalide ({}): {}", path.as_ref().display(), e))
    }
}

impl Default for Config {
    fn default() -> Self {
        Self {
            server: ServerConfig::default(),
            database: DatabaseConfig::default(),
            library: LibraryConfig::default(),
            auth: AuthConfig::default(),
            admin: AdminConfig::default(),
        }
    }
}