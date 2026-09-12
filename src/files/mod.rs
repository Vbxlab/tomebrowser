// Navigation et gestion des fichiers — listing répertoire, permissions par dossier

use crate::models::{FileEntry, Permission};
use std::path::Path;

/// Erreurs du module files.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("chemin inexistant: {0}")]
    NotFound(String),
    #[error("permission refusée: {0}")]
    Forbidden(String),
    #[error("erreur IO: {0}")]
    Io(#[from] std::io::Error),
}

impl FileError {
    /// Code HTTP associé à l'erreur.
    pub fn status_code(&self) -> u16 {
        match self {
            FileError::NotFound(_) => 404,
            FileError::Forbidden(_) => 403,
            FileError::Io(_) => 500,
        }
    }
}

/// Vérifie qu'un path est autorisé pour l'utilisateur selon ses permissions.
///
/// - L'admin a accès à tout.
/// - Un utilisateur normal ne voit que les paths qui commencent par (ou sont)
///   un des paths pour lesquels il a `can_read`.
/// - Un utilisateur sans permissions ne voit rien.
pub fn check_path_permission(path: &str, permissions: &[Permission], is_admin: bool) -> bool {
    if is_admin {
        return true;
    }

    // Normaliser le path demandé : garantir un '/' initial et supprimer le trailing '/'
    let normalized = normalize_path(path);

    for perm in permissions {
        if !perm.can_read {
            continue;
        }
        let perm_path = normalize_path(&perm.path.to_string_lossy());
        if normalized == perm_path {
            return true;
        }
        // Le path demandé est-il un sous-chemin de la permission ?
        if normalized.starts_with(&format!("{}/", perm_path)) {
            return true;
        }
    }

    false
}

/// Vérifie si l'utilisateur a le droit d'écriture sur un path.
///
/// - L'admin a tous les droits.
/// - Un utilisateur a le droit d'écriture seulement si il a une permission
///   avec `can_write=true` sur un path parent (ou identique) du path demandé.
pub fn check_write_permission(path: &str, permissions: &[Permission], is_admin: bool) -> bool {
    if is_admin {
        return true;
    }

    let normalized = normalize_path(path);

    for perm in permissions {
        if !perm.can_write {
            continue;
        }
        let perm_path = normalize_path(&perm.path.to_string_lossy());
        if normalized == perm_path {
            return true;
        }
        if normalized.starts_with(&format!("{}/", perm_path)) {
            return true;
        }
    }

    false
}

/// Vérifie si une entrée (dossier/fichier) est visible pour l'utilisateur
/// à un niveau donné du système de fichiers.
///
/// - Si l'utilisateur a une permission directe sur ce path → visible.
/// - Si l'utilisateur a une permission sur un sous-chemin de ce path → visible
///   (le dossier parent doit être visible pour pouvoir naviguer vers le sous-dossier).
/// - Si l'utilisateur a une permission sur un chemin parent de ce path → visible
///   (il a accès à tout le contenu du dossier autorisé).
fn is_entry_visible(entry_path: &str, permissions: &[Permission], is_admin: bool) -> bool {
    if is_admin {
        return true;
    }

    let normalized = normalize_path(entry_path);

    for perm in permissions {
        if !perm.can_read {
            continue;
        }
        let perm_path = normalize_path(&perm.path.to_string_lossy());

        // Le path demandé est exactement la permission
        if normalized == perm_path {
            return true;
        }
        // Le path demandé est un sous-chemin de la permission (accès direct)
        if normalized.starts_with(&format!("{}/", perm_path)) {
            return true;
        }
        // La permission est un sous-chemin du path demandé
        // → le dossier parent doit être visible pour permettre la navigation
        if perm_path.starts_with(&format!("{}/", normalized)) {
            return true;
        }
    }

    false
}

/// Normalise un path : garantit un '/' initial, supprime le trailing '/'.
fn normalize_path(path: &str) -> String {
    let trimmed = path.trim_start_matches('/');
    let trimmed = trimmed.trim_end_matches('/');
    if trimmed.is_empty() {
        String::from("/")
    } else {
        format!("/{}", trimmed)
    }
}

/// Liste le contenu d'un dossier sur le système de fichiers.
///
/// - `root` : chemin racine de la bibliothèque (ex: `/data/books`)
/// - `requested_path` : path relatif demandé (ex: `Sci-Fi/Asimov` ou chaîne vide pour la racine)
/// - `permissions` : permissions de l'utilisateur
/// - `is_admin` : si l'utilisateur est admin (voit tout)
///
/// Retourne une liste de `FileEntry` triée : dossiers d'abord, puis fichiers, par ordre alphabétique.
pub fn list_directory(
    root: &Path,
    requested_path: &str,
    permissions: &[Permission],
    is_admin: bool,
) -> Result<Vec<FileEntry>, FileError> {
    // Vérifier les permissions
    // Cas spécial : la racine (path vide ou "/") est accessible si l'utilisateur
    // a au moins une permission en lecture (non-admin). Les entrées individuelles
    // seront filtrées par is_entry_visible.
    let normalized = normalize_path(requested_path);
    if !is_admin && normalized == "/" {
        let has_any_read = permissions.iter().any(|p| p.can_read);
        if !has_any_read {
            return Err(FileError::Forbidden(requested_path.to_string()));
        }
    } else if !check_path_permission(requested_path, permissions, is_admin) {
        return Err(FileError::Forbidden(requested_path.to_string()));
    }

    // Construire le chemin complet
    let full_path = build_full_path(root, requested_path);

    // Vérifier que le path est toujours sous root (sécurité : pas de traversal)
    if !full_path.starts_with(root) {
        return Err(FileError::Forbidden(requested_path.to_string()));
    }

    // Vérifier que le dossier existe
    if !full_path.exists() {
        return Err(FileError::NotFound(requested_path.to_string()));
    }

    if !full_path.is_dir() {
        return Err(FileError::NotFound(requested_path.to_string()));
    }

    // Lire le contenu du dossier
    let entries = std::fs::read_dir(&full_path)?;

    // Le path relatif courant (normalisé) pour construire les paths des entrées
    let current_normalized = normalize_path(requested_path);

    let mut file_entries: Vec<FileEntry> = entries
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| {
            let metadata = entry.metadata().ok()?;
            let name = entry.file_name().to_string_lossy().to_string();

            // Ignorer les fichiers cachés
            if name.starts_with('.') {
                return None;
            }

            // Construire le path relatif complet de cette entrée pour vérifier les permissions
            let entry_path = if current_normalized == "/" {
                format!("/{}", name)
            } else {
                format!("{}/{}", current_normalized, name)
            };

            // Filtrer selon les permissions : un utilisateur non-admin ne voit que
            // les entrées qui sont soit couvertes par une permission, soit un parent
            // d'une permission (pour permettre la navigation).
            if !is_entry_visible(&entry_path, permissions, is_admin) {
                return None;
            }

            let is_directory = metadata.is_dir();
            let size = metadata.len();
            let modified = metadata
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| {
                    chrono::DateTime::from_timestamp(d.as_secs() as i64, d.subsec_nanos())
                        .unwrap_or_else(|| chrono::Utc::now())
                })
                .unwrap_or_else(|| chrono::Utc::now());

            let format = if is_directory {
                None
            } else {
                detect_format(&name)
            };

            Some(FileEntry {
                name,
                is_directory,
                size,
                modified,
                format,
            })
        })
        .collect();

    // Trier : dossiers d'abord, puis fichiers, par ordre alphabétique
    file_entries.sort_by(|a, b| {
        match (a.is_directory, b.is_directory) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
        }
    });

    Ok(file_entries)
}

/// Construit le chemin complet sur le système de fichiers.
fn build_full_path(root: &Path, requested_path: &str) -> std::path::PathBuf {
    let cleaned = requested_path
        .trim_start_matches('/')
        .trim_end_matches('/');

    if cleaned.is_empty() {
        root.to_path_buf()
    } else {
        root.join(cleaned)
    }
}

/// Détecte le format d'un fichier à partir de son extension.
fn detect_format(name: &str) -> Option<String> {
    let ext = name.rsplit('.').next()?.to_lowercase();
    match ext.as_str() {
        "epub" => Some("epub".to_string()),
        "pdf" => Some("pdf".to_string()),
        "cbz" | "cbr" => Some("comic".to_string()),
        "txt" => Some("txt".to_string()),
        "mobi" | "azw" | "azw3" => Some("mobi".to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Permission;
    use std::path::PathBuf;

    fn make_perm(path: &str, can_read: bool) -> Permission {
        Permission {
            id: 1,
            user_id: 1,
            path: PathBuf::from(path),
            can_read,
            can_write: false,
            can_delete: false,
        }
    }

    fn make_write_perm(path: &str, can_read: bool, can_write: bool) -> Permission {
        Permission {
            id: 1,
            user_id: 1,
            path: PathBuf::from(path),
            can_read,
            can_write,
            can_delete: false,
        }
    }

    #[test]
    fn test_admin_has_access_to_everything() {
        assert!(check_path_permission("/Sci-Fi", &[], true));
        assert!(check_path_permission("/Sci-Fi/Asimov", &[], true));
        assert!(check_path_permission("/Fantasy", &[], true));
        assert!(check_path_permission("/", &[], true));
    }

    #[test]
    fn test_user_without_permissions_sees_nothing() {
        assert!(!check_path_permission("/Sci-Fi", &[], false));
        assert!(!check_path_permission("/Sci-Fi/Asimov", &[], false));
        assert!(!check_path_permission("/", &[], false));
    }

    #[test]
    fn test_user_with_scifi_perm() {
        let perms = vec![make_perm("/Sci-Fi", true)];

        // Accès autorisé
        assert!(check_path_permission("/Sci-Fi", &perms, false));
        assert!(check_path_permission("/Sci-Fi/Asimov", &perms, false));
        assert!(
            check_path_permission("/Sci-Fi/Asimov/Foundation.epub", &perms, false),
            "Un sous-chemin de /Sci-Fi doit être autorisé"
        );

        // Accès refusé
        assert!(!check_path_permission("/Fantasy", &perms, false));
        assert!(!check_path_permission("/Fantasy/Tolkien", &perms, false));
        assert!(!check_path_permission("/", &perms, false));
    }

    #[test]
    fn test_user_with_multiple_perms() {
        let perms = vec![
            make_perm("/Sci-Fi", true),
            make_perm("/Fantasy", true),
        ];

        assert!(check_path_permission("/Sci-Fi/Asimov", &perms, false));
        assert!(check_path_permission("/Fantasy/Tolkien", &perms, false));
        assert!(!check_path_permission("/Horror", &perms, false));
    }

    #[test]
    fn test_perm_without_can_read_is_ignored() {
        let perms = vec![make_perm("/Sci-Fi", false)];
        assert!(!check_path_permission("/Sci-Fi", &perms, false));
        assert!(!check_path_permission("/Sci-Fi/Asimov", &perms, false));
    }

    #[test]
    fn test_path_normalization() {
        let perms = vec![make_perm("/Sci-Fi", true)];

        // Le path sans '/' initial doit aussi fonctionner
        assert!(check_path_permission("Sci-Fi", &perms, false));
        assert!(check_path_permission("Sci-Fi/Asimov", &perms, false));
        assert!(check_path_permission("Sci-Fi/", &perms, false));
    }

    // --- T051 : Tests pour check_write_permission ---

    #[test]
    fn test_write_admin_has_all_rights() {
        assert!(check_write_permission("/Sci-Fi", &[], true));
        assert!(check_write_permission("/Sci-Fi/Asimov", &[], true));
        assert!(check_write_permission("/anywhere", &[], true));
    }

    #[test]
    fn test_write_user_without_perms() {
        assert!(!check_write_permission("/Sci-Fi", &[], false));
        assert!(!check_write_permission("/Sci-Fi/Asimov", &[], false));
    }

    #[test]
    fn test_write_user_with_can_write() {
        let perms = vec![make_write_perm("/Sci-Fi", true, true)];

        // Accès en écriture autorisé
        assert!(check_write_permission("/Sci-Fi", &perms, false));
        assert!(check_write_permission("/Sci-Fi/Asimov", &perms, false));
        assert!(check_write_permission("/Sci-Fi/Asimov/Foundation.epub", &perms, false));

        // Accès refusé pour les autres dossiers
        assert!(!check_write_permission("/Fantasy", &perms, false));
        assert!(!check_write_permission("/Fantasy/Tolkien", &perms, false));
    }

    #[test]
    fn test_write_user_with_read_only() {
        let perms = vec![make_write_perm("/Sci-Fi", true, false)];

        // Pas de droit d'écriture même sur le dossier autorisé en lecture
        assert!(!check_write_permission("/Sci-Fi", &perms, false));
        assert!(!check_write_permission("/Sci-Fi/Asimov", &perms, false));
    }

    // --- T051 : Tests pour list_directory avec permissions ---

    #[test]
    fn test_list_directory_admin_sees_all() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // Créer des dossiers
        std::fs::create_dir(root.join("Sci-Fi")).unwrap();
        std::fs::create_dir(root.join("Sci-Fi").join("Asimov")).unwrap();
        std::fs::create_dir(root.join("Fantasy")).unwrap();
        std::fs::write(root.join("Sci-Fi").join("book.epub"), b"epub").unwrap();
        std::fs::write(root.join("Fantasy").join("book.epub"), b"epub").unwrap();

        // L'admin voit tout à la racine
        let entries = list_directory(root, "", &[], true).unwrap();
        assert_eq!(entries.len(), 2); // Sci-Fi et Fantasy
        assert!(entries.iter().any(|e| e.name == "Sci-Fi"));
        assert!(entries.iter().any(|e| e.name == "Fantasy"));

        // L'admin voit tout dans Sci-Fi
        let entries = list_directory(root, "/Sci-Fi", &[], true).unwrap();
        assert_eq!(entries.len(), 2); // Asimov et book.epub
    }

    #[test]
    fn test_list_directory_user_with_scifi_perm() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("Sci-Fi")).unwrap();
        std::fs::create_dir(root.join("Sci-Fi").join("Asimov")).unwrap();
        std::fs::create_dir(root.join("Fantasy")).unwrap();
        std::fs::write(root.join("Sci-Fi").join("book.epub"), b"epub").unwrap();
        std::fs::write(root.join("Fantasy").join("book.epub"), b"epub").unwrap();

        let perms = vec![make_perm("/Sci-Fi", true)];

        // À la racine : l'utilisateur ne voit que Sci-Fi (pas Fantasy)
        let entries = list_directory(root, "", &perms, false).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].name, "Sci-Fi");
        assert!(entries[0].is_directory);

        // Dans /Sci-Fi : l'utilisateur voit tout le contenu
        let entries = list_directory(root, "/Sci-Fi", &perms, false).unwrap();
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().any(|e| e.name == "Asimov"));
        assert!(entries.iter().any(|e| e.name == "book.epub"));

        // Dans /Sci-Fi/Asimov : l'utilisateur voit le contenu
        let entries = list_directory(root, "/Sci-Fi/Asimov", &perms, false).unwrap();
        assert_eq!(entries.len(), 0); // dossier vide

        // /Fantasy est interdit
        let result = list_directory(root, "/Fantasy", &perms, false);
        assert!(result.is_err());
        match result.unwrap_err() {
            FileError::Forbidden(_) => {}
            other => panic!("Expected Forbidden, got {:?}", other),
        }
    }

    #[test]
    fn test_list_directory_user_without_perms() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("Sci-Fi")).unwrap();
        std::fs::create_dir(root.join("Fantasy")).unwrap();

        // Utilisateur sans permissions : la racine est vide
        let result = list_directory(root, "", &[], false);
        assert!(result.is_err()); // Forbidden sur la racine
    }
}