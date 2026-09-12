# Feature Specification: TomeBrowser

**Feature Branch**: `001-tomebrowser-initial`

**Created**: 2026-08-31

**Status**: Draft

**Input**: User description: "Un mix entre Calibre Web et FileBrowser — un lecteur de fichiers livres en mode web qui ne classe pas par métadonnées, même s'il les gère, mais par structure de répertoire comme FileBrowser."

## User Scenarios & Testing

### User Story 1 - Navigation par répertoire (Priority: P1)

Un utilisateur connecté accède à l'interface et navigue dans ses fichiers comme dans un explorateur. Il voit l'arborescence des dossiers, peut entrer dans un dossier, revenir au parent, et voir la liste des fichiers (livres) qu'il contient. La navigation est purement structurelle — pas de tri par auteur, genre, ou autre métadonnée.

**Why this priority**: C'est la fondation du produit. Sans navigation par répertoire, TomeBrowser n'existe pas. C'est ce qui le distingue de Calibre Web.

**Independent Test**: Un utilisateur peut se connecter, naviguer dans l'arborescence de dossiers et atteindre un fichier de livre. MVP viable à lui seul.

**Acceptance Scenarios**:

1. **Given** un utilisateur authentifié avec accès au dossier racine, **When** il ouvre l'interface, **Then** il voit la liste des dossiers et fichiers à la racine de son périmètre
2. **Given** un utilisateur dans un dossier, **When** il clique sur un sous-dossier, **Then** le contenu du sous-dossier s'affiche
3. **Given** un utilisateur dans un sous-dossier, **When** il clique sur "dossier parent", **Then** il revient au dossier parent
4. **Given** un utilisateur sans accès à un dossier, **When** il tente d'y accéder (via URL), **Then** il obtient une erreur 403

---

### User Story 2 - Lecture de livres en ligne (Priority: P1)

Un utilisateur trouve un livre dans l'arborescence et peut le lire directement dans le navigateur, sans téléchargement. Le lecteur s'ouvre dans la même interface. Les formats EPUB et PDF sont supportés au minimum.

**Why this priority**: Sans lecteur, c'est juste un explorateur de fichiers. Le lecteur fait de TomeBrowser un outil de lecture, pas juste de classement.

**Independent Test**: Un utilisateur peut ouvrir un fichier EPUB et un fichier PDF depuis l'explorateur et les lire dans le navigateur.

**Acceptance Scenarios**:

1. **Given** un utilisateur dans un dossier contenant un fichier EPUB, **When** il clique sur le fichier, **Then** le lecteur EPUB s'ouvre dans le navigateur avec le contenu du livre
2. **Given** un utilisateur dans un dossier contenant un fichier PDF, **When** il clique sur le fichier, **Then** le PDF s'affiche dans le navigateur avec navigation entre les pages
3. **Given** un utilisateur en train de lire un livre, **When** il ferme le lecteur et revient plus tard, **Then** il reprend à la dernière position de lecture
4. **Given** un utilisateur qui tente d'ouvrir un format non supporté, **When** il clique sur le fichier, **Then** un message indique que le format n'est pas lisible en ligne et propose le téléchargement

---

### User Story 3 - Authentification et inscription (Priority: P1)

Un visiteur peut créer un compte sur la page d'accueil. Une fois inscrit, il se connecte avec son identifiant et mot de passe. Un admin peut voir la liste des utilisateurs et assigner des permissions.

**Why this priority**: Sans authentification, pas de gestion de permissions. C'est le prérequis pour le multi-utilisateurs.

**Independent Test**: Un visiteur peut s'inscrire, se connecter, et un admin peut lui attribuer un accès à un dossier.

**Acceptance Scenarios**:

1. **Given** un visiteur sans compte, **When** il remplit le formulaire d'inscription (identifiant + email + mot de passe) et accepte la politique de confidentialité, **Then** un compte est créé avec le statut "sans permissions"
2. **Given** un utilisateur enregistré, **When** il saisit ses identifiants, **Then** il est connecté et redirigé vers l'interface
3. **Given** un utilisateur connecté, **When** il clique sur "déconnexion", **Then** il est déconnecté et retourne à la page de login
4. **Given** un admin connecté, **When** il accède au panneau d'administration, **Then** il voit la liste des utilisateurs et leurs permissions actuelles
5. **Given** un utilisateur connecté, **When** il accède à ses paramètres de compte, **Then** il peut voir ses données personnelles (identifiant, email) et supprimer son compte
6. **Given** un utilisateur qui supprime son compte, **When** il confirme la suppression, **Then** son compte, ses permissions et ses positions de lecture sont définitivement supprimés

---

### User Story 4 - Gestion des permissions par l'admin (Priority: P2)

Un admin peut assigner des permissions à un utilisateur : accès en lecture et/ou écriture à des dossiers spécifiques. L'utilisateur ne voit que les dossiers pour lesquels il a une permission.

**Why this priority**: Essentiel pour le multi-utilisateurs mais nécessite l'authentification (US3) et la navigation (US1) en prérequis.

**Independent Test**: Un admin peut donner accès à un dossier à un utilisateur, et cet utilisateur peut ensuite naviguer dans ce dossier mais pas dans les autres.

**Acceptance Scenarios**:

1. **Given** un admin connecté, **When** il sélectionne un utilisateur et lui attribue un droit de lecture sur le dossier `/Sci-Fi`, **Then** cet utilisateur voit le dossier `/Sci-Fi` dans son arborescence
2. **Given** un utilisateur avec droit de lecture sur `/Sci-Fi` uniquement, **When** il navigue, **Then** il ne voit que `/Sci-Fi` et son contenu
3. **Given** un admin connecté, **When** il attribue un droit d'écriture sur un dossier à un utilisateur, **Then** cet utilisateur peut uploader des fichiers dans ce dossier
4. **Given** un admin connecté, **When** il retire une permission à un utilisateur, **Then** ce dossier disparaît de l'arborescence de l'utilisateur

---

### User Story 5 - Métadonnées et recherche (Priority: P2)

L'utilisateur peut voir les métadonnées d'un livre (titre, auteur, couverture) dans une vue détaillée. Il peut effectuer une recherche textuelle qui utilise les métadonnées ET les noms de fichiers pour trouver des livres, indépendamment de leur localisation dans l'arborescence.

**Why this priority**: Enrichit l'expérience mais n'est pas critique pour le MVP. La navigation par dossier reste primaire.

**Independent Test**: Un utilisateur peut rechercher "Asimov" et voir tous les livres correspondants (par nom de fichier ou métadonnée), puis cliquer pour naviguer vers le fichier.

**Acceptance Scenarios**:

1. **Given** un utilisateur dans un dossier, **When** il clique sur "détails" d'un fichier EPUB, **Then** les métadonnées (titre, auteur, couverture, résumé) s'affichent
2. **Given** un utilisateur avec accès à plusieurs dossiers, **When** il tape "Asimov" dans la barre de recherche, **Then** une liste de fichiers correspondants s'affiche (par nom de fichier ou métadonnée)
3. **Given** un utilisateur sur un résultat de recherche, **When** il clique sur un résultat, **Then** il est redirigé vers le dossier contenant le fichier, ou le lecteur s'ouvre directement

---

### User Story 6 - Upload et gestion de fichiers (Priority: P3)

Un utilisateur avec droits d'écriture sur un dossier peut y uploader des fichiers (livres). Il peut aussi créer des sous-dossiers, renommer et déplacer des fichiers.

**Why this priority**: Utile mais pas essentiel au lancement. La gestion des fichiers peut se faire via le système de fichiers directement.

**Independent Test**: Un utilisateur avec droits d'écriture peut uploader un fichier dans un dossier et le voir apparaître dans l'arborescence.

**Acceptance Scenarios**:

1. **Given** un utilisateur avec droit d'écriture sur `/Sci-Fi`, **When** il clique sur "upload" et sélectionne un fichier EPUB, **Then** le fichier est uploadé et apparaît dans le dossier
2. **Given** un utilisateur avec droit d'écriture, **When** il crée un sous-dossier, **Then** le sous-dossier apparaît dans l'arborescence
3. **Given** un utilisateur avec droit d'écriture, **When** il renomme un fichier, **Then** le fichier est renommé dans l'interface et sur le disque

### Edge Cases

- **Fichier corrompu**: Que se passe-t-il si un EPUB/PDF est corrompu ? → Afficher un message d'erreur clair dans le lecteur, pas de crash
- **Fichier très volumineux**: Un PDF de 500 Mo — le lecteur doit gérer le streaming/lazy loading, pas tout charger en mémoire
- **Nom de fichier avec caractères spéciaux**: Gestion correcte des accents, espaces, caractères Unicode
- **Dossier vide**: Afficher un message "dossier vide" plutôt qu'une page blanche
- **Permission retirée pendant une session active**: L'utilisateur doit être redirigé ou voir un message d'erreur s'il tente d'accéder à un dossier dont la permission a été retirée à chaud
- **Étagère personnelle**: Un utilisateur sans aucune permission ne voit rien — il faut un message clair ("Aucun dossier accessible, contactez l'administrateur")
- **Concurrent edit**: Deux utilisateurs éditant/renommant le même fichier simultanément — dernier écrit gagne, avec notification
- **Format non supporté**: Fichier .mobi, .azw3, .cbz — message indiquant que le format n'est pas lisible en ligne, proposition de téléchargement

## Requirements

### Functional Requirements

- **FR-001**: Le système DOIT afficher l'arborescence des dossiers comme navigation principale
- **FR-002**: Le système DOIT supporter la lecture en ligne des formats EPUB et PDF
- **FR-003**: Le système DOIT permettre l'inscription libre de nouveaux utilisateurs (identifiant + email + mot de passe)
- **FR-004**: Le système DOIT authentifier les utilisateurs par identifiant + mot de passe
- **FR-005**: Le système DOIT permettre à un admin d'assigner des permissions par dossier (lecture et/ou écriture)
- **FR-015**: Le système DOIT informer l'utilisateur lors de l'inscription des données personnelles collectées (identifiant, email, positions de lecture) et nécessiter son consentement explicite (case à cocher)
- **FR-016**: Le système DOIT permettre à un utilisateur de supprimer son compte et toutes ses données associées (permissions, positions de lecture, préférences) — droit à l'effacement RGPD
- **FR-017**: Le système DOIT permettre à un utilisateur de consulter ses données personnelles depuis son profil — droit d'accès RGPD
- **FR-018**: Le système NE DOIT PAS collecter de données de tracking, d'analytics ou de logs de navigation au-delà des logs techniques nécessaires au fonctionnement (erreurs, sécurité)
- **FR-019**: Le système NE DOIT PAS partager ni vendre les données personnelles à des tiers
- **FR-006**: Le système DOIT masquer les dossiers sans permission pour un utilisateur donné
- **FR-007**: Le système DOIT extraire et afficher les métadonnées des livres (titre, auteur, couverture)
- **FR-008**: Le système DOIT proposer une recherche textuelle sur les noms de fichiers et les métadonnées
- **FR-009**: Le système DOIT mémoriser la position de lecture par utilisateur et par livre
- **FR-010**: Le système DOIT permettre l'upload de fichiers pour les utilisateurs avec droit d'écriture
- **FR-011**: Le système DOIT gérer la création de sous-dossiers, renommage et déplacement de fichiers (droit d'écriture requis)
- **FR-012**: Le système DOIT proposer un téléchargement de fichier pour les formats non supportés en lecture
- **FR-013**: Le système DOIT afficher un panneau d'administration pour l'admin (liste utilisateurs, gestion des permissions)
- **FR-014**: Les mots de passe DOIVENT être hashés (bcrypt ou équivalent)

### Key Entities

- **User**: identifiant, email, mot de passe hashé, rôle (admin ou utilisateur standard), date de création, consentement RGPD (date)
- **Permission**: utilisateur, chemin de dossier, niveau (lecture et/ou écriture)
- **Book / File**: nom de fichier, chemin, taille, format, métadonnées extraites (titre, auteur, couverture, résumé)
- **ReadingProgress**: utilisateur, fichier, position de lecture, timestamp

## Success Criteria

### Measurable Outcomes

- **SC-001**: Un utilisateur peut naviguer jusqu'à un livre et le lire en moins de 3 clics après connexion
- **SC-002**: Le lecteur EPUB/PDF se charge en moins de 2 secondes pour un fichier de taille moyenne (< 10 Mo)
- **SC-003**: La recherche retourne des résultats en moins de 500ms sur une bibliothèque de 10 000 fichiers
- **SC-004**: Un admin peut assigner une permission à un utilisateur en moins de 30 secondes
- **SC-005**: L'application tourne avec moins de 256 Mo de RAM en utilisation normale

## Assumptions

- Les utilisateurs ont une connexion internet stable
- Le serveur hébergeant TomeBrowser a accès au système de fichiers où sont stockés les livres
- La majorité des livres sont au format EPUB ou PDF
- Le nombre d'utilisateurs simultanés est faible (< 50) — contexte d'usage familial/personnel
- L'interface est principalement utilisée sur desktop, mais doit rester utilisable sur mobile
- Les métadonnées peuvent être extraites au moment du scan/accès, pas besoin d'une base de données complexe pour les stocker (un cache suffit)
- Le serveur utilise un système de fichiers standard (ext4, btrfs, etc.)
- L'application est conforme au RGPD : minimisation des données, pas de tracking, droit d'accès et d'effacement, consentement explicite à l'inscription
- L'email est requis à l'inscription (récupération de compte) mais n'est pas utilisé à des fins marketing