# Tasks: TomeBrowser

**Input**: Design documents from `/specs/001-tomebrowser-initial/`

**Prerequisites**: plan.md (required), spec.md (required)

**Organization**: Tasks grouped by user story pour permettre une implémentation et des tests indépendants.

## Format: `[ID] [P?] [Story] Description`

- **[P]**: Peut tourner en parallèle (fichiers différents, pas de dépendances)
- **[Story]**: User story rattachée (US1, US2, US3, US4, US5, US6)
- Chemins basés sur la structure définie dans plan.md

---

## Phase 1: Setup (Infrastructure partagée)

**Purpose**: Initialisation du projet Rust et structure de base

- [ ] T001 Initialiser le projet Cargo (`cargo init`) avec la structure définie dans plan.md
- [ ] T002 [P] Configurer `Cargo.toml` avec les dépendances : axum, tokio, tower-cookies, askama, rust-embed, serde, toml, argon2, rusqlite, sqlx (features mariadb + postgres optionnels)
- [ ] T003 [P] Créer `config.example.toml` avec la structure définie dans le plan
- [ ] T004 [P] Créer le `.gitignore` (target/, *.db, config.toml, .env)
- [ ] T005 [P] Créer le `Dockerfile` multi-stage (build Rust + image finale minimal)
- [ ] T006 [P] Créer le `README.md` de base (description, installation rapide, config)

---

## Phase 2: Foundational (Prérequis bloquants)

**Purpose**: Infrastructure de base requise avant toute user story

**⚠️ CRITIQUE**: Aucune user story ne peut commencer avant la fin de cette phase

- [ ] T007 Implémenter `src/config/mod.rs` : parsing TOML avec serde, structure `Config` avec sous-sections (server, database, library, auth, admin)
- [ ] T008 [P] Implémenter `src/models/mod.rs` : structs `User`, `Permission`, `File`, `ReadingProgress`, `Metadata` avec serde
- [ ] T009 Implémenter `src/db/mod.rs` : trait `Database` avec méthodes CRUD pour users, permissions, progress, metadata cache
- [ ] T010 [P] Implémenter `src/db/sqlite.rs` : implémentation SQLite du trait `Database` via rusqlite
- [ ] T011 [P] Implémenter `src/db/mariadb.rs` : implémentation MariaDB du trait `Database` via sqlx (feature flag `db-mariadb`)
- [ ] T012 [P] Implémenter `src/db/postgres.rs` : implémentation PostgreSQL du trait `Database` via sqlx (feature flag `db-postgres`)
- [ ] T013 Créer les migrations SQL : `migrations/sqlite/`, `migrations/mariadb/`, `migrations/postgres/` (schémas users, permissions, reading_progress, metadata_cache)
- [ ] T014 [P] Implémenter `src/auth/mod.rs` : hash argon2, vérification, gestion des cookies de session, middleware d'authentification Axum
- [ ] T015 [P] Implémenter la sélection de backend DB au démarrage dans `src/main.rs` selon `config.database.backend` (fallback SQLite)
- [ ] T016 [P] Configurer le serveur Axum dans `src/main.rs` : router principal, middleware (logging, auth, static files via rust-embed)
- [ ] T017 [P] Créer les templates Askama de base : `templates/base.html` (layout commun avec header/footer), `templates/login.html`
- [ ] T018 [P] Télécharger et intégrer les assets frontend : HTMX, epub.js, pdf.js dans `static/js/`, CSS minimal dans `static/css/`
- [ ] T019 Implémenter la création de l'admin initial au premier lancement (mot de passe généré, affiché dans les logs)

**Checkpoint**: Foundation prête — les user stories peuvent commencer

---

## Phase 3: User Story 1 — Navigation par répertoire (Priority: P1) 🎯 MVP

**Goal**: Un utilisateur connecté peut naviguer dans l'arborescence de dossiers comme dans un explorateur de fichiers

**Independent Test**: Un utilisateur se connecte, navigue dans les dossiers, atteint un fichier de livre

### Implementation

- [ ] T020 [P] [US1] Implémenter `src/files/mod.rs` : lecture de l'arborescence du système de fichiers, filtrage par permissions de l'utilisateur, retour structuré (dossiers + fichiers avec nom, taille, type)
- [ ] T021 [P] [US1] Implémenter le handler API `GET /browse` dans `src/api/mod.rs` : liste le contenu d'un dossier pour l'utilisateur connecté, vérifie les permissions
- [ ] T022 [P] [US1] Implémenter le handler API `GET /browse?path=...` : navigation dans un sous-dossier, avec vérification que le path est dans le périmètre autorisé de l'utilisateur
- [ ] T023 [US1] Créer le template `templates/browse.html` : affichage de l'arborescence (dossiers cliquables, fichiers avec icône selon format), breadcrumb pour retour au parent, intégration HTMX pour navigation sans rechargement
- [ ] T024 [US1] Implémenter la vérification de permission par dossier : comparer le path demandé avec les permissions de l'utilisateur, renvoyer 403 si non autorisé
- [ ] T025 [US1] Tester : navigation racine → sous-dossier → parent, accès à un dossier non autorisé → 403

**Checkpoint**: US1 fonctionnel — navigation par dossier opérationnelle

---

## Phase 4: User Story 2 — Lecture de livres en ligne (Priority: P1) 🎯 MVP

**Goal**: Un utilisateur peut lire des fichiers EPUB et PDF directement dans le navigateur

**Independent Test**: Ouverture d'un EPUB et d'un PDF depuis le navigateur de fichiers

### Implementation

- [ ] T026 [P] [US2] Implémenter `src/reader/mod.rs` : servir un fichier en streaming (range requests pour PDF), vérification des permissions avant accès
- [ ] T027 [P] [US2] Implémenter le handler API `GET /read/:path` dans `src/api/mod.rs` : sert le fichier pour lecture, set des headers appropriés (Content-Type, Accept-Ranges)
- [ ] T028 [P] [US2] Implémenter le handler API `POST /api/progress` : sauvegarde la position de lecture (cfi pour EPUB, page pour PDF) dans la DB
- [ ] T029 [P] [US2] Implémenter le handler API `GET /api/progress?file=...` : récupère la position de lecture sauvegardée
- [ ] T030 [US2] Créer le template `templates/reader.html` : intègre epub.js pour les EPUB (rendu, navigation chapitres, signets), pdf.js pour les PDF (navigation pages, zoom)
- [ ] T031 [US2] Implémenter la logique côté client : détection du format, chargement du bon lecteur, restauration de la position au chargement, sauvegarde périodique de la position
- [ ] T032 [US2] Gérer les formats non supportés : message clair + proposition de téléchargement (`GET /download/:path`)
- [ ] T033 [US2] Tester : ouverture EPUB, ouverture PDF, reprise de position, format non supporté

**Checkpoint**: US2 fonctionnel — lecteur de livres en ligne opérationnel

---

## Phase 5: User Story 3 — Authentification et inscription (Priority: P1) 🎯 MVP

**Goal**: Un visiteur peut créer un compte, se connecter, se déconnecter. Un admin voit les utilisateurs.

**Independent Test**: Inscription → connexion → déconnexion → panneau admin visible

### Implementation

- [ ] T034 [P] [US3] Implémenter le handler `POST /register` dans `src/api/mod.rs` : inscription (identifiant + email + mot de passe + consentement RGPD), validation des champs, hash argon2
- [ ] T035 [P] [US3] Implémenter le handler `POST /login` : vérification identifiant + mot de passe, création du cookie de session
- [ ] T036 [P] [US3] Implémenter le handler `POST /logout` : destruction de la session
- [ ] T037 [P] [US3] Implémenter le handler `GET /account` : affichage du profil (identifiant, email, date de création, consentement RGPD)
- [ ] T038 [P] [US3] Implémenter le handler `POST /account/delete` : suppression du compte et de toutes les données associées (permissions, progress, metadata) — droit à l'effacement RGPD
- [ ] T039 [US3] Créer le template `templates/login.html` : formulaire d'inscription + connexion, case à cocher consentement RGPD, lien vers politique de confidentialité
- [ ] T040 [US3] Créer le template `templates/account.html` : profil utilisateur, bouton de suppression de compte avec confirmation
- [ ] T041 [US3] Créer le template `templates/admin.html` : liste des utilisateurs (identifiant, email, rôle, date de création), permissions actuelles
- [ ] T042 [US3] Implémenter la page de politique de confidentialité (`templates/privacy.html`) : données collectées, droits RGPD, pas de tracking
- [ ] T043 [US3] Implémenter la validation côté serveur : identifiant unique, email valide, mot de passe robuste (longueur min, complexité)
- [ ] T044 [US3] Tester : inscription, login, logout, accès admin, suppression compte, doublon identifiant, email invalide

**Checkpoint**: US3 fonctionnel — authentification, inscription et RGPD opérationnels

---

## Phase 6: User Story 4 — Gestion des permissions par l'admin (Priority: P2)

**Goal**: Un admin peut assigner des permissions par dossier (lecture et/ou écriture) aux utilisateurs

**Independent Test**: Admin assigne un dossier à un utilisateur → l'utilisateur le voit, les autres non

### Implementation

- [ ] T045 [P] [US4] Implémenter le handler `POST /admin/permissions` : assigner une permission (user_id, path, niveau lecture et/ou Écriture)
- [ ] T046 [P] [US4] Implémenter le handler `DELETE /admin/permissions/:id` : retirer une permission
- [ ] T047 [P] [US4] Implémenter le handler `GET /admin/permissions/:user_id` : lister les permissions d'un utilisateur
- [ ] T048 [US4] Enrichir `templates/admin.html` : interface de gestion des permissions (sélection utilisateur, sélection dossier via arborescence, choix niveau), liste des permissions existantes avec bouton de suppression
- [ ] T049 [US4] Intégrer le filtrage des permissions dans `src/files/mod.rs` (déjà partiellement fait en US1, finaliser ici) : un utilisateur ne voit que les dossiers pour lesquels il a une permission
- [ ] T050 [US4] Implémenter la vérification des droits d'écriture dans `src/upload/mod.rs` : refus si pas de permission d'écriture sur le dossier cible
- [ ] T051 [US4] Tester : assignation permission, utilisateur voit le dossier, retrait permission, dossier disparaît, accès URL direct → 403

**Checkpoint**: US4 fonctionnel — gestion des permissions opérationnelle

---

## Phase 7: User Story 5 — Métadonnées et recherche (Priority: P2)

**Goal**: Un utilisateur peut voir les métadonnées d'un livre et rechercher across toute sa bibliothèque

**Independent Test**: Recherche "Asimov" → résultats par nom de fichier et métadonnées → clic navigue vers le fichier

### Implementation

- [ ] T052 [P] [US5] Implémenter `src/metadata/mod.rs` : extraction métadonnées EPUB (titre, auteur, couverture, résumé via parsing OPF), extraction métadonnées PDF (titre, auteur via lopdf)
- [ ] T053 [P] [US5] Implémenter le scan de bibliothèque : parcours périodique (selon `library.scan_interval`), extraction et cache des métadonnées en DB
- [ ] T054 [P] [US5] Implémenter `src/search/mod.rs` : recherche full-text sur noms de fichiers + métadonnées en cache, filtrée par permissions de l'utilisateur
- [ ] T055 [P] [US5] Implémenter le handler `GET /search?q=...` : retourne les résultats filtrés par permissions
- [ ] T056 [P] [US5] Implémenter le handler `GET /api/metadata?file=...` : retourne les métadonnées d'un fichier spécifique
- [ ] T057 [US5] Créer le template `templates/search.html` : barre de recherche dans le header, résultats avec couverture + titre + auteur + chemin, clic → navigation vers le fichier ou ouverture du lecteur
- [ ] T058 [US5] Ajouter la vue détaillée des métadonnées dans `templates/browse.html` : panel latéral ou modal avec couverture, titre, auteur, résumé
- [ ] T059 [US5] Tester : recherche par nom de fichier, recherche par métadonnée, résultats filtrés par permissions, affichage métadonnées

**Checkpoint**: US5 fonctionnel — métadonnées et recherche opérationnelles

---

## Phase 8: User Story 6 — Upload et gestion de fichiers (Priority: P3)

**Goal**: Un utilisateur avec droits d'écriture peut uploader, créer des dossiers, renommer et déplacer des fichiers

**Independent Test**: Upload d'un fichier EPUB → apparaît dans l'arborescence

### Implementation

- [ ] T060 [P] [US6] Implémenter `src/upload/mod.rs` : upload de fichier (multipart), création de sous-dossier, renommage, déplacement — avec vérification des droits d'écriture
- [ ] T061 [P] [US6] Implémenter le handler `POST /upload` : upload d'un fichier dans un dossier cible
- [ ] T062 [P] [US6] Implémenter le handler `POST /mkdir` : création d'un sous-dossier
- [ ] T063 [P] [US6] Implémenter le handler `POST /rename` : renommage d'un fichier ou dossier
- [ ] T064 [P] [US6] Implémenter le handler `POST /move` : déplacement d'un fichier
- [ ] T065 [US6] Enrichir `templates/browse.html` : bouton "Upload" (si droit d'écriture), bouton "Nouveau dossier", menu contextuel par fichier (renommer, déplacer, supprimer) — visible uniquement si droit d'écriture
- [ ] T066 [US6] Gérer les cas limites : fichier déjà existant (écraser ? renommer ?), nom invalide, espace disque insuffisant
- [ ] T067 [US6] Tester : upload, mkdir, rename, move, refus sans droit d'écriture, fichier existant

**Checkpoint**: US6 fonctionnel — gestion de fichiers opérationnelle

---

## Phase 9: Polish & Cross-Cutting

**Purpose**: Améliorations transversales

- [ ] T068 [P] Documentation : README.md complet (installation, config, déploiement Docker, multi-DB)
- [ ] T069 [P] Page de politique de confidentialité complète et accessible depuis l'inscription et le footer
- [ ] T070 [P] Tests d'intégration end-to-end : parcours complet (inscription → login → navigation → lecture → recherche)
- [ ] T071 [P] Hardening sécurité : rate limiting sur login/register, CSRF protection, headers de sécurité (CSP, X-Frame-Options)
- [ ] T072 [P] Optimisation : lazy loading des couvertures, pagination des résultats de recherche, cache des métadonnées en mémoire
- [ ] T073 [P] Responsive design : adaptation mobile (navigation, lecteur, admin)
- [ ] T074 [P] Accessibilité : labels ARIA, navigation clavier, contrastes
- [ ] T075 Validation finale : tous les scénarios d'acceptance de la spec passent

---

## Dependencies & Execution Order

### Phase Dependencies

- **Setup (Phase 1)**: Pas de dépendances — démarrage immédiat
- **Foundational (Phase 2)**: Dépend de Setup — BLOQUE toutes les user stories
- **US1, US2, US3 (P1)**: Dépendent de Foundational — peuvent tourner en parallèle
- **US4 (P2)**: Dépend de Foundational + US3 (besoin du système d'auth/users)
- **US5 (P2)**: Dépend de Foundational + US1 (besoin du système de fichiers)
- **US6 (P3)**: Dépend de Foundational + US1 + US4 (besoin du système de fichiers + permissions)
- **Polish (Phase 9)**: Dépend de toutes les US voulues

### MVP Strategy

1. Phase 1 (Setup) + Phase 2 (Foundational)
2. Phase 3 (US1) + Phase 4 (US2) + Phase 5 (US3) en parallèle
3. **VALIDATION MVP** — navigation + lecture + auth fonctionnels
4. Phase 6 (US4) + Phase 7 (US5) en parallèle
5. Phase 8 (US6)
6. Phase 9 (Polish)

### Parallel Opportunities

- Toutes les tâches [P] d'une même phase peuvent tourner en parallèle
- US1, US2, US3 sont indépendantes après Foundational
- US4 et US5 sont indépendantes après leurs prérequis respectifs

---

## Notes

- [P] = fichiers différents, pas de dépendances
- Commit après chaque tâche ou groupe logique
- Validation à chaque checkpoint
- Les tests d'intégration (T070) peuvent être écrits en parallèle des US