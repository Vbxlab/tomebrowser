# TomeBrowser Constitution

## Core Principles

### I. Structure de répertoire d'abord
La navigation principale se fait par l'arborescence des dossiers, à la manière de FileBrowser. Les métadonnées ne dictent jamais l'organisation des fichiers. L'utilisateur navigue comme dans un explorateur de fichiers.

### II. Lecteur web intégré
TomeBrowser inclut un lecteur de livres en ligne supportant les formats courants (EPUB, PDF, et autres formats textuels). La lecture se fait directement dans le navigateur, sans téléchargement requis.

### III. Métadonnées en arrière-plan
Les métadonnées des livres (auteur, titre, ISBN, couverture, etc.) sont extraite, stockée et utilisable — notamment pour la recherche et l'affichage — mais elles ne structurent jamais la navigation principale. Elles sont une couche d'information, pas une couche d'organisation.

### IV. Léger et auto-hébergeable
Déploiement simple, peu de dépendances, tourne sur un serveur personnel. Pas de infrastructure lourde requise. Un binaire ou un conteneur Docker suffisent.

### V. Multi-utilisateurs avec permissions admin
Inscription libre — un visiteur peut créer son compte. Les droits d'accès (quels dossiers, lecture et/ou écriture) sont assignés exclusivement par un administrateur. Un utilisateur ne voit et ne fait que ce qui lui est permis. Pas d'auto-attribution de droits.

### VI. Interface épurée
Pas de surcharge de fonctionnalités. Simple, efficace, rapide. L'objectif est de trouver et lire des livres, pas d'être une usine à gaz.

## Contraintes techniques

- **Backend** : à définir lors de la phase de planification, mais privilégier une stack légère et maintenable
- **Formats supportés** : EPUB et PDF au minimum, extensibilité pour d'autres formats
- **Authentification** : système de sessions, mots de passe hashés (bcrypt ou équivalent)
- **Permissions** : modèle par dossier (path-based), avec droits de lecture et/ou écriture
- **Déploiement** : binaire unique ou conteneur Docker, configuration via fichier unique

## Processus de développement

- Suivre le workflow Spec Kit : specify → plan → tasks → implement → converge
- Tests à chaque étape, validation de la convergence avant cloture d'une feature
- Commits propres et documentés

## Governance

Cette constitution prime sur toute autre décision de développement. Toute modification doit être documentée, justifiée, et validée par le mainteneur du projet.

**Version**: 1.0.0 | **Ratified**: 2026-08-31 | **Last Amended**: 2026-08-31