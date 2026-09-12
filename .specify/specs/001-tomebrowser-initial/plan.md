# Implementation Plan: TomeBrowser

**Branch**: `001-tomebrowser-initial` | **Date**: 2026-08-31 | **Spec**: specs/001-tomebrowser-initial/spec.md

## Summary

TomeBrowser est une application web de gestion et lecture de livres numériques. Le principe : navigation par structure de répertoire (à la FileBrowser) avec un lecteur intégré (EPUB/PDF), gestion multi-utilisateurs avec permissions par dossier, et respect du RGPD. Stack légère, auto-hébergeable, binaire unique.

## Technical Context

**Language/Version**: Rust (dernière stable) — compilé, binaire unique, très faible empreinte mémoire, parfait pour auto-hébergement

**Primary Dependencies**:
- **Backend**: Axum (serveur HTTP async,建立在 Tokio), Askama (templates HTML type-safe côté serveur)
- **Lecteur EPUB**: côté client — epub.js (Readium) pour le rendu EPUB dans le navigateur
- **Lecteur PDF**: pdf.js (Mozilla) côté client
- **Frontend**: HTML/CSS + HTMX pour l'interactivité légère (pas de framework lourd, pas de build tooling JS)
- **Authentification**: cookies signés (tower-cookies) + argon2 pour le hash des mots de passe (plus moderne que bcrypt)
- **Embed assets**: rust-embed pour intégrer les assets frontend dans le binaire

**Storage**: 
- **Fichiers livres**: système de fichiers directement (point de montage configuré)
- **Données utilisateurs, permissions, positions de lecture**: base de données abstraite via trait, avec implémentations:
  - **SQLite** (par défaut, embarqué via rusqlite, aucun serveur externe requis)
  - **MariaDB/MySQL** (optionnel, via sqlx)
  - **PostgreSQL** (optionnel, via sqlx)
  - **Sélection au runtime** via la configuration — fallback automatique sur SQLite si ni MariaDB ni PostgreSQL ne sont configurés
- **Cache métadonnées**: même base de données (extraction à la volée lors du scan/accès)

**Testing**: `cargo test` (tests unitaires + tests d'intégration HTTP avec reqwest)

**Target Platform**: Linux server (binaire unique ou conteneur Docker)

**Project Type**: web-service (backend Rust + frontend statique intégré)

**Performance Goals**: 
- Chargement du lecteur < 2s pour un fichier < 10 Mo
- Recherche < 500ms sur 10 000 fichiers
- < 128 Mo de RAM en utilisation normale (Rust plus économe que Go/Python)

**Constraints**: 
- Binaire unique ou conteneur Docker
- Configuration via fichier unique (TOML ou YAML)
- Pas de dépendance externe au runtime (SQLite embarqué par défaut)
- Base de données optionnelle : MariaDB ou PostgreSQL si configuré, SQLite sinon

**Scale/Scope**: < 50 utilisateurs simultanés, bibliothèque jusqu'à ~10 000 fichiers

## Constitution Check

| Principe | Conformité |
|---|---|
| I. Structure de répertoire d'abord | ✅ Navigation principale par arborescence, métadonnées en secondaire |
| II. Lecteur web intégré | ✅ epub.js + pdf.js côté client |
| III. Métadonnées en arrière-plan | ✅ Extraction à la volée, cache en DB, recherche optionnelle |
| IV. Léger et auto-hébergeable | ✅ Rust + SQLite par défaut, binaire unique, pas de DB externe requise |
| V. Multi-utilisateurs avec permissions admin | ✅ Inscription libre, permissions par dossier gérées par admin |
| VI. Interface épurée | ✅ HTMX + HTML/CSS vanilla, pas de framework frontend lourd |

## Project Structure

```text
tomebrowser/
├── Cargo.toml
├── Cargo.lock
├── src/
│   ├── main.rs                  # Point d'entrée
│   ├── config/                  # Chargement config (TOML)
│   │   └── mod.rs
│   ├── models/                  # Modèles de données (User, Permission, File, ReadingProgress)
│   │   └── mod.rs
│   ├── db/                      # Couche d'abstraction base de données
│   │   ├── mod.rs               # Trait Database
│   │   ├── sqlite.rs            # Implémentation SQLite (par défaut)
│   │   ├── mariadb.rs           # Implémentation MariaDB/MySQL
│   │   └── postgres.rs          # Implémentation PostgreSQL
│   ├── auth/                    # Inscription, login, sessions, argon2
│   │   └── mod.rs
│   ├── files/                   # Navigation arborescence, permissions par dossier
│   │   └── mod.rs
│   ├── reader/                  # Servir les fichiers pour lecture (EPUB/PDF, streaming)
│   │   └── mod.rs
│   ├── metadata/                # Extraction métadonnées (epub, pdf)
│   │   └── mod.rs
│   ├── search/                  # Recherche sur noms de fichiers + métadonnées
│   │   └── mod.rs
│   ├── upload/                  # Upload et gestion de fichiers
│   │   └── mod.rs
│   └── api/                     # Handlers HTTP (routes Axum)
│       └── mod.rs
├── templates/                   # Templates Askama (HTML)
│   ├── login.html
│   ├── browse.html              # Navigation par dossier
│   ├── reader.html              # Lecteur EPUB/PDF
│   ├── search.html
│   ├── admin.html               # Panneau admin
│   └── account.html             # Profil utilisateur, suppression compte
├── static/                      # Assets statiques (embed via rust-embed)
│   ├── css/
│   ├── js/
│   │   ├── htmx.min.js
│   │   ├── epub.js
│   │   └── pdf.js
│   └── assets/
├── migrations/                  # Migrations SQL (SQLite, MariaDB, PostgreSQL)
├── config.example.toml          # Exemple de configuration
├── Dockerfile                   # Build d'image Docker (multi-stage)
└── README.md
```

**Structure Decision**: Structure Rust standard (src/ avec modules), frontend statique servi directement par le binaire (via rust-embed). Pas de séparation backend/frontend — tout est dans le même binaire. Les templates HTML sont rendus côté serveur avec Askama (type-safe, compilé), l'interactivité est gérée par HTMX. La couche DB est abstraite via un trait Rust, permettant l'implémentation multi-backend.

## Architecture

```
┌─────────────────────────────────────────────┐
│                Navigateur                    │
│   HTML/CSS + HTMX + epub.js + pdf.js         │
└──────────────┬──────────────────────────────┘
               │ HTTP
┌──────────────▼──────────────────────────────┐
│            TomeBrowser (Rust)                │
│  ┌─────────┐ ┌──────────┐ ┌──────────┐       │
│  │  Auth   │ │ Files    │ │ Reader   │       │
│  │(cookies)│ │ (Tree)   │ │ (Stream) │       │
│  └─────────┘ └──────────┘ └──────────┘       │
│  ┌─────────┐ ┌──────────┐ ┌──────────┐       │
│  │ Search  │ │ Metadata │ │ Upload   │       │
│  │         │ │ (Cache)  │ │          │       │
│  └─────────┘ └──────────┘ └──────────┘       │
│  ┌─────────────────────────────────────────┐ │
│  │          Trait Database                 │ │
│  └─────────────┬───────────────────────────┘ │
│  ┌─────────────▼───────────────────────────┐ │
│  │   SQLite │ MariaDB │ PostgreSQL        │ │
│  │ (défaut) │ (opt.)  │ (opt.)            │ │
│  └─────────────────────────────────────────┘ │
└──────────────────────────────────────────────┘
               │
┌──────────────▼──────────────────────────────┐
│         Système de fichiers                  │
│       (bibliothèque de livres)               │
└──────────────────────────────────────────────┘
```

## Dépendances clés

| Dépendance | Rôle | Côté |
|---|---|---|
| axum | Serveur HTTP async | Backend |
| tokio | Runtime async | Backend |
| tower-cookies | Gestion des cookies de session | Backend |
| askama | Templates HTML type-safe (compilés) | Backend |
| rust-embed | Intégration des assets frontend dans le binaire | Backend |
| rusqlite | SQLite embarqué (backend par défaut) | Backend |
| sqlx | MariaDB/PostgreSQL (backends optionnels) | Backend |
| argon2 (argon2 crate) | Hash des mots de passe | Backend |
| serde + toml | Parsing configuration | Backend |
| epub (epub crate ou parsing manuel) | Extraction métadonnées EPUB | Backend |
| lopdf | Extraction métadonnées PDF | Backend |
| reqwest | Tests d'intégration HTTP | Tests |
| HTMX | Interactivité légère sans framework | Frontend |
| epub.js (Readium) | Rendu EPUB dans le navigateur | Frontend |
| pdf.js (Mozilla) | Rendu PDF dans le navigateur | Frontend |

## Configuration

```toml
# config.example.toml

[server]
port = 8080
host = "0.0.0.0"

[database]
# backend = "sqlite"     # par défaut si non spécifié
# backend = "mariadb"    # nécessite [database.mariadb]
# backend = "postgres"   # nécessite [database.postgres]
# Si non spécifié ou backend injoignable → fallback SQLite

[database.sqlite]
path = "./tomebrowser.db"

# [database.mariadb]
# host = "localhost"
# port = 3306
# name = "tomebrowser"
# user = "tomebrowser"
# password = "secret"

# [database.postgres]
# host = "localhost"
# port = 5432
# name = "tomebrowser"
# user = "tomebrowser"
# password = "secret"

[library]
root = "/data/books"
scan_interval = "15m"

[auth]
session_timeout = "24h"
argon2_memory_kib = 19456
argon2_iterations = 2
argon2_parallelism = 1

[admin]
# Premier utilisateur créé automatiquement au premier lancement
# Mot de passe généré et affiché dans les logs
```

## Stratégie multi-DB

- Un trait `Database` définit l'interface commune (CRUD users, permissions, progress, metadata cache)
- Trois implémentations : `SqliteDb`, `MariaDb`, `PostgresDb`
- La sélection se fait au démarrage selon `database.backend` dans la config
- Si `backend` n'est pas spécifié ou vide → SQLite
- Si MariaDB/PostgreSQL configuré mais injoignable au démarrage → erreur claire (pas de fallback silencieux en production, fallback SQLite uniquement si `backend` non spécifié)
- Migrations séparées par backend dans `migrations/{sqlite,mariadb,postgres}/`
- Les feature flags Cargo contrôlent quels backends sont compilés :
  - `--features db-sqlite` (activé par défaut)
  - `--features db-mariadb`
  - `--features db-postgres`
  - `--all-features` pour tout compiler

## Complex Tracking

Aucune violation de constitution. Pas de complexité justifiée nécessaire.