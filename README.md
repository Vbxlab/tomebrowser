# TomeBrowser

Lecteur de livres numériques auto-hébergeable — navigation par structure de répertoire, lecteur EPUB/PDF en ligne, multi-utilisateurs avec permissions fines par dossier.

Pensé comme un croisement entre **Calibre Web** (lecture de livres en ligne) et **FileBrowser** (navigation par dossiers). TomeBrowser ne gère pas une base de livres au format Calibre — il expose directement l'arborescence du système de fichiers et permet de lire les fichiers en ligne.

## Fonctionnalités

- **Navigation par dossier** — parcours de la bibliothèque comme un explorateur de fichiers, avec fil d'Ariane
- **Lecteur EPUB en ligne** — via [epub.js](https://github.com/futurepress/epub.js), reprise à la dernière position (CFI)
- **Lecteur PDF en ligne** — via [pdf.js](https://github.com/mozilla/pdf.js), navigation page par page, zoom
- **Multi-utilisateurs** — comptes avec authentification Argon2id, sessions HttpOnly
- **Permissions par dossier** — l'admin peut accorder des droits de lecture/écriture par chemin (ex: `/Sci-Fi` en lecture seule)
- **Recherche** — par nom de fichier et métadonnées (titre, auteur), avec couvertures
- **Upload et gestion de fichiers** — téléversement, création de dossiers, renommage, déplacement, suppression (selon permissions)
- **Conformité RGPD** — consentement obligatoire à l'inscription, page de confidentialité, droit d'accès et d'effacement
- **Métadonnées** — extraction automatique des métadonnées EPUB/PDF (titre, auteur, description, couverture), scan périodique
- **Admin initial automatique** — au premier lancement, un compte admin est créé avec un mot de passe aléatoire affiché dans les logs

## Installation

### From source

**Prérequis :** Rust toolchain (rustup, cargo), édition 2021.

```bash
git clone https://github.com/votre-utilisateur/tomebrowser.git
cd tomebrowser
cargo build --release
```

Le binaire est généré dans `target/release/tomebrowser`.

### Docker

```bash
docker build -t tomebrowser .
docker run -p 8080:8080 \
  -v /path/to/books:/data/books \
  -v /path/to/data:/app/data \
  tomebrowser
```

Le `Dockerfile` inclus fait un build multi-stage (image finale basée sur Debian slim).

### Assets frontend (obligatoire)

Seules les librairies tierces sont à télécharger (JSZip, incluse dans le dépôt, est requise par epub.js ; les scripts applicatifs `reader.js` et les CSS sont dans le dépôt) :

```bash
cd static/js

# HTMX — interactivité légère (navigation sans rechargement)
wget https://unpkg.com/htmx.org/dist/htmx.min.js

# epub.js — lecteur EPUB côté client
wget https://unpkg.com/epubjs/dist/epub.min.js

# JSZip — REQUIS par epub.js (décompression des EPUB) — doit être chargé AVANT epub.js
wget https://unpkg.com/jszip@3.10.1/dist/jszip.min.js

# pdf.js v3 (format UMD, compatible) — lecteur PDF côté client
wget https://unpkg.com/pdfjs-dist@3.11.174/legacy/build/pdf.min.js
wget https://unpkg.com/pdfjs-dist@3.11.174/legacy/build/pdf.worker.min.js
```

> ⚠️ **pdf.js v4+ utilise des modules ES (.mjs) non compatibles avec le code actuel.** Restez en v3.11.174.

Vérifiez que `static/js/` contient bien : `htmx.min.js`, `epub.min.js`, `jszip.min.js`, `pdf.min.js`, `pdf.worker.min.js` (+ `reader.js` déjà présent).

> ⚠️ **epub.js exige la librairie globale `JSZip`.** Sans elle, l'affichage échoue avec « Cannot load book at … ». Le template du reader la charge en premier.

### Premier lancement

1. Téléchargez les assets frontend (voir ci-dessus).
2. Copiez `config.example.toml` en `config.toml` et ajustez les paramètres (notamment `library.root`).
3. Lancez l'application : `./tomebrowser` (ou `cargo run`).
4. Au premier démarrage, si la base est vide, un compte **admin** est créé automatiquement. Mot de passe : 
   - si `[admin] password = "..."` est défini dans `config.toml`, avec ce mot de passe exact ;
   - sinon un mot de passe aléatoire affiché dans les logs — **changez-le dès la première connexion** (page Compte → « Changer de mot de passe »).

## Configuration

Le fichier `config.toml` (à côté de l'exécutable) contient toute la configuration. S'il est absent, les valeurs par défaut sont utilisées.

### Section `[server]`

| Champ | Défaut | Description |
|-------|--------|-------------|
| `port` | `8080` | Port d'écoute |
| `host` | `0.0.0.0` | Adresse d'écoute (`0.0.0.0` = toutes les interfaces) |

### Section `[database]`

| Champ | Défaut | Description |
|-------|--------|-------------|
| `backend` | `sqlite` | Backend de base de données : `sqlite`, `mariadb`, ou `postgres` |

### Section `[database.sqlite]`

| Champ | Défaut | Description |
|-------|--------|-------------|
| `path` | `./tomebrowser.db` | Chemin du fichier SQLite |

### Section `[database.mariadb]` *(optionnelle, nécessite `--features db-mariadb`)*

| Champ | Description |
|-------|-------------|
| `host` | Hôte du serveur MariaDB |
| `port` | Port (généralement 3306) |
| `name` | Nom de la base de données |
| `user` | Nom d'utilisateur |
| `password` | Mot de passe |

### Section `[database.postgres]` *(optionnelle, nécessite `--features db-postgres`)*

| Champ | Description |
|-------|-------------|
| `host` | Hôte du serveur PostgreSQL |
| `port` | Port (généralement 5432) |
| `name` | Nom de la base de données |
| `user` | Nom d'utilisateur |
| `password` | Mot de passe |

### Section `[library]`

| Champ | Défaut | Description |
|-------|--------|-------------|
| `root` | `/data/books` | Chemin racine de la bibliothèque (les livres sont servis depuis ce dossier) |
| `scan_interval` | `15m` | Intervalle entre deux scans de la bibliothèque (format : `15m`, `1h`, `30s`). **Modifiable à chaud depuis l'admin** (⚙️ Réglages généraux, persisté en base — l'intervalle réglé dans l'UI prime sur celui du fichier). |

### Section `[auth]`

| Champ | Défaut | Description |
|-------|--------|-------------|
| `session_timeout` | `24h` | Durée de validité des sessions |
| `argon2_memory_kib` | `19456` | Mémoire Argon2id en Kio (19456 = 19 MiB) |
| `argon2_iterations` | `2` | Nombre d'itérations Argon2id |
| `argon2_parallelism` | `1` | Degré de parallélisme Argon2id |

### Section `[admin]`

| Champ | Défaut | Description |
|-------|--------|-------------|
| `password` | *(aléatoire)* | Mot de passe de l'admin initial, créé au premier lancement. S'il est vide ou absent, un mot de passe aléatoire est généré et affiché dans les logs. |

## Backends de base de données

TomeBrowser supporte trois backends de base de données, sélectionnés par feature flags à la compilation :

| Backend | Feature flag | Description |
|---------|-------------|-------------|
| **SQLite** | `db-sqlite` (défaut) | Backend par défaut, un seul fichier, aucun serveur externe requis. Utilise `rusqlite` avec SQLite bundled. |
| **MariaDB** | `db-mariadb` | Pour les déploiements multi-instances ou à fort trafic. Utilise `sqlx` avec le driver MySQL. |
| **PostgreSQL** | `db-postgres` | Pour les environnements PostgreSQL existants. Utilise `sqlx` avec le driver PostgreSQL. |

### Compilation avec un backend spécifique

```bash
# SQLite (défaut)
cargo build --release

# MariaDB
cargo build --release --no-default-features --features db-mariadb

# PostgreSQL
cargo build --release --no-default-features --features db-postgres
```

### Docker avec un backend spécifique

```bash
docker build -t tomebrowser --build-arg FEATURES=db-postgres .
```

## Stack technique

| Composant | Technologie |
|-----------|-------------|
| Langage | Rust (édition 2021) |
| Framework web | [Axum](https://github.com/tokio-rs/axum) 0.8 |
| Runtime async | [Tokio](https://tokio.rs) |
| Templates | [Askama](https://github.com/djc/askama) (templates compilés type-safe) |
| Interactivité | [HTMX](https://htmx.org) (navigation sans rechargement) |
| DB — SQLite | [rusqlite](https://github.com/rusqlite/rusqlite) (bundled) |
| DB — MariaDB | [sqlx](https://github.com/launchbadge/sqlx) (MySQL) |
| DB — PostgreSQL | [sqlx](https://github.com/launchbadge/sqlx) (PostgreSQL) |
| Hash mots de passe | [Argon2](https://crates.io/crates/argon2) (Argon2id) |
| Sessions | [tower-cookies](https://github.com/leonardo-pinto-oliveira/tower-cookies) (cookies HttpOnly) |
| Lecture EPUB | [epub.js](https://github.com/futurepress/epub.js) (côté client) |
| Lecture PDF | [pdf.js](https://github.com/mozilla/pdf.js) (côté client) |
| Embed assets | [rust-embed](https://github.com/pyrossh/rust-embed) |

## Licence

MIT. Voir le fichier `LICENSE` pour les détails.

## Contribuer

### Build de développement

```bash
cargo build              # compilation debug
cargo check              # vérification rapide (sans binaire)
cargo test               # tests unitaires et d'intégration
cargo clippy             # lints
```

### Structure du projet

```
src/
├── main.rs          — point d'entrée, router, state, admin initial
├── api/mod.rs       — toutes les routes HTTP (pages + API JSON)
├── auth/mod.rs      — Argon2, sessions, extracteur AuthUser
├── config/mod.rs    — parsing du config.toml
├── db/              — trait Database + implémentations (sqlite, mariadb, postgres)
├── files/mod.rs     — listing de dossiers, vérification de permissions
├── metadata/mod.rs  — extraction métadonnées EPUB/PDF, scan périodique
├── models/mod.rs    — structs (User, Permission, Metadata, etc.)
├── reader/mod.rs    — servir un fichier, content-type, anti path-traversal
├── search/mod.rs    — recherche full-text (fichiers + métadonnées)
├── templates.rs     — structs de templates Askama
├── upload/mod.rs    — upload, mkdir, rename, move, delete
└── validation.rs    — validation username/email/password
```

### Tests

Les tests unitaires sont dans chaque module (`#[cfg(test)] mod tests`). Les tests d'intégration sont dans `tests/integration.rs`.

```bash
cargo test                    # tous les tests
cargo test -- --nocapture     # avec output visible
```