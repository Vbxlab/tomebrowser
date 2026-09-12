// Upload et gestion de fichiers — téléversement, création de dossiers, renommage, déplacement, suppression
// T060 + T066 + T067

use std::path::{Path, PathBuf};
use thiserror::Error;

/// Taille maximale par défaut : 100 MB
pub const DEFAULT_MAX_FILE_SIZE: usize = 100 * 1024 * 1024;

/// Erreurs du module upload.
#[derive(Debug, Error)]
pub enum UploadError {
    #[error("chemin inexistant: {0}")]
    NotFound(String),

    #[error("permission refusée: {0}")]
    PermissionDenied(String),

    #[error("une entrée avec ce nom existe déjà: {0}")]
    AlreadyExists(String),

    #[error("chemin invalide: {0}")]
    InvalidPath(String),

    #[error("erreur d'entrée/sortie: {0}")]
    Io(#[from] std::io::Error),

    #[error("fichier trop volumineux: {0} octets (max {1})")]
    FileTooLarge(usize, usize),

    #[error("espace disque insuffisant")]
    InsufficientStorage,
}

impl UploadError {
    /// Code HTTP associé à l'erreur.
    pub fn status_code(&self) -> u16 {
        match self {
            UploadError::NotFound(_) => 404,
            UploadError::PermissionDenied(_) => 403,
            UploadError::AlreadyExists(_) => 409,
            UploadError::InvalidPath(_) => 400,
            UploadError::Io(_) => 500,
            UploadError::FileTooLarge(_, _) => 413,
            UploadError::InsufficientStorage => 507,
        }
    }
}

/// Vérifie qu'un path relatif est sûr (pas de path traversal, pas de chemin absolu).
/// Retourne le path normalisé (sans slash initial ni final).
fn validate_rel_path(path: &str) -> Result<String, UploadError> {
    if path.is_empty() {
        // La racine est valide (chemin vide)
        return Ok(String::new());
    }

    // Pas de chemin absolu
    if path.starts_with('/') || path.starts_with('\\') {
        return Err(UploadError::InvalidPath(
            "le chemin ne peut pas être absolu".to_string(),
        ));
    }

    // Pas de `..` dans aucun composant du path
    for component in path.split('/') {
        if component == ".." {
            return Err(UploadError::InvalidPath(
                "le chemin ne peut pas contenir '..'".to_string(),
            ));
        }
        if component == "\\" {
            return Err(UploadError::InvalidPath(
                "le chemin ne peut pas contenir '\\'".to_string(),
            ));
        }
    }

    // Pas de caractères non-printables
    if path.chars().any(|c| c.is_control() || c == '\0') {
        return Err(UploadError::InvalidPath(
            "le chemin contient des caractères non-printables".to_string(),
        ));
    }

    // Nettoyer les slashs multiples et trailing
    let cleaned: String = path
        .split('/')
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("/");

    Ok(cleaned)
}

/// Vérifie qu'un nom de fichier/dossier est valide.
fn validate_name(name: &str) -> Result<(), UploadError> {
    if name.is_empty() {
        return Err(UploadError::InvalidPath("le nom ne peut pas être vide".to_string()));
    }

    // Pas de slash (le nom ne doit pas contenir de séparateur)
    if name.contains('/') || name.contains('\\') {
        return Err(UploadError::InvalidPath(
            "le nom ne peut pas contenir '/' ou '\\'".to_string(),
        ));
    }

    // Pas de `..`
    if name == ".." || name == "." {
        return Err(UploadError::InvalidPath(
            "le nom ne peut pas être '.' ou '..'".to_string(),
        ));
    }

    // Pas de caractères non-printables
    if name.chars().any(|c| c.is_control() || c == '\0') {
        return Err(UploadError::InvalidPath(
            "le nom contient des caractères non-printables".to_string(),
        ));
    }

    Ok(())
}

/// Construit le chemin complet sur le système de fichiers et vérifie qu'il reste sous root.
fn build_safe_path(root: &Path, rel_path: &str) -> Result<PathBuf, UploadError> {
    let cleaned = validate_rel_path(rel_path)?;

    let full_path = if cleaned.is_empty() {
        root.to_path_buf()
    } else {
        root.join(&cleaned)
    };

    // Vérification de sécurité : le chemin doit rester sous root
    if !full_path.starts_with(root) {
        return Err(UploadError::PermissionDenied(
            "le chemin sort de la racine de la bibliothèque".to_string(),
        ));
    }

    Ok(full_path)
}

/// Extrait le dossier parent d'un path relatif.
fn parent_of(rel_path: &str) -> String {
    match rel_path.rsplit_once('/') {
        Some((parent, _)) => parent.to_string(),
        None => String::new(),
    }
}

/// Ajoute un suffixe `_1`, `_2`, etc. avant l'extension si le fichier existe déjà.
fn resolve_conflict(dir: &Path, filename: &str) -> String {
    if !dir.join(filename).exists() {
        return filename.to_string();
    }

    // Séparer le nom de base et l'extension
    let (stem, ext) = match filename.rsplit_once('.') {
        Some((s, e)) => (s, format!(".{}", e)),
        None => (filename, String::new()),
    };

    for counter in 1..u32::MAX {
        let candidate = format!("{}_{}{}", stem, counter, ext);
        if !dir.join(&candidate).exists() {
            return candidate;
        }
    }

    // Fallback improbable
    format!("{}_99999{}", stem, ext)
}

/// T060 — Téléverse un fichier dans le dossier cible.
///
/// - `library_root` : chemin racine de la bibliothèque
/// - `dest_dir` : dossier de destination relatif (ex: "Sci-Fi/Asimov")
/// - `filename` : nom du fichier à créer
/// - `data` : contenu binaire du fichier
///
/// En cas de conflit de nom, ajoute un suffixe `_1`, `_2`, etc. avant l'extension.
pub fn upload_file(
    library_root: &Path,
    dest_dir: &str,
    filename: &str,
    data: &[u8],
) -> Result<(), UploadError> {
    upload_file_with_limit(library_root, dest_dir, filename, data, DEFAULT_MAX_FILE_SIZE)
}

/// T061 — Upload avec limite de taille personnalisée.
pub fn upload_file_with_limit(
    library_root: &Path,
    dest_dir: &str,
    filename: &str,
    data: &[u8],
    max_size: usize,
) -> Result<(), UploadError> {
    // Vérifier la taille
    if data.len() > max_size {
        return Err(UploadError::FileTooLarge(data.len(), max_size));
    }

    // Valider le nom du fichier
    validate_name(filename)?;

    // Construire le chemin du dossier de destination
    let dest_path = build_safe_path(library_root, dest_dir)?;

    // Vérifier que le dossier de destination existe
    if !dest_path.exists() {
        return Err(UploadError::NotFound(format!(
            "dossier de destination introuvable: {}",
            dest_dir
        )));
    }

    if !dest_path.is_dir() {
        return Err(UploadError::NotFound(format!(
            "la destination n'est pas un dossier: {}",
            dest_dir
        )));
    }

    // Résoudre les conflits de nom
    let final_name = resolve_conflict(&dest_path, filename);
    let file_path = dest_path.join(&final_name);

    // Écrire le fichier
    std::fs::write(&file_path, data).map_err(|e| {
        // Détecter le manque d'espace disque (errno ENOSPC)
        if e.raw_os_error() == Some(28) {
            UploadError::InsufficientStorage
        } else {
            UploadError::Io(e)
        }
    })?;

    Ok(())
}

/// T060 — Crée un sous-dossier dans un dossier parent.
///
/// - `library_root` : chemin racine de la bibliothèque
/// - `parent` : dossier parent relatif (ex: "Sci-Fi/Asimov")
/// - `name` : nom du nouveau dossier
pub fn create_directory(
    library_root: &Path,
    parent: &str,
    name: &str,
) -> Result<(), UploadError> {
    validate_name(name)?;

    let parent_path = build_safe_path(library_root, parent)?;

    if !parent_path.exists() {
        return Err(UploadError::NotFound(format!(
            "dossier parent introuvable: {}",
            parent
        )));
    }

    if !parent_path.is_dir() {
        return Err(UploadError::NotFound(format!(
            "le parent n'est pas un dossier: {}",
            parent
        )));
    }

    let new_dir = parent_path.join(name);

    if new_dir.exists() {
        return Err(UploadError::AlreadyExists(name.to_string()));
    }

    std::fs::create_dir(&new_dir)?;

    Ok(())
}

/// T060 — Renomme un fichier ou dossier.
///
/// - `library_root` : chemin racine de la bibliothèque
/// - `path` : chemin relatif de l'entrée à renommer (ex: "Sci-Fi/Asimov/Foundation.epub")
/// - `new_name` : nouveau nom (sans le chemin parent)
pub fn rename_entry(
    library_root: &Path,
    path: &str,
    new_name: &str,
) -> Result<(), UploadError> {
    validate_name(new_name)?;

    let src_path = build_safe_path(library_root, path)?;

    if !src_path.exists() {
        return Err(UploadError::NotFound(path.to_string()));
    }

    // Construire le chemin de destination (même dossier parent, nouveau nom)
    let parent = src_path
        .parent()
        .ok_or_else(|| UploadError::InvalidPath("impossible de déterminer le dossier parent".to_string()))?;

    let dest_path = parent.join(new_name);

    // Vérifier que le dest reste sous root
    if !dest_path.starts_with(library_root) {
        return Err(UploadError::PermissionDenied(
            "le chemin de destination sort de la bibliothèque".to_string(),
        ));
    }

    if dest_path.exists() {
        return Err(UploadError::AlreadyExists(new_name.to_string()));
    }

    std::fs::rename(&src_path, &dest_path)?;

    Ok(())
}

/// T060 — Déplace un fichier ou dossier vers un autre dossier.
///
/// - `library_root` : chemin racine de la bibliothèque
/// - `src` : chemin relatif de l'entrée à déplacer (ex: "Sci-Fi/Asimov/Foundation.epub")
/// - `dest_dir` : dossier de destination relatif (ex: "Sci-Fi/Asimov/Trilogy")
pub fn move_entry(
    library_root: &Path,
    src: &str,
    dest_dir: &str,
) -> Result<(), UploadError> {
    let src_path = build_safe_path(library_root, src)?;

    if !src_path.exists() {
        return Err(UploadError::NotFound(src.to_string()));
    }

    let dest_dir_path = build_safe_path(library_root, dest_dir)?;

    if !dest_dir_path.exists() {
        return Err(UploadError::NotFound(format!(
            "dossier de destination introuvable: {}",
            dest_dir
        )));
    }

    if !dest_dir_path.is_dir() {
        return Err(UploadError::NotFound(format!(
            "la destination n'est pas un dossier: {}",
            dest_dir
        )));
    }

    // Vérifier qu'on ne déplace pas un dossier dans lui-même ou un de ses sous-dossiers
    if src_path.is_dir() && dest_dir_path.starts_with(&src_path) {
        return Err(UploadError::InvalidPath(
            "impossible de déplacer un dossier dans lui-même".to_string(),
        ));
    }

    // Extraire le nom de l'entrée source
    let entry_name = src_path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| UploadError::InvalidPath("nom de fichier invalide".to_string()))?;

    // Résoudre les conflits de nom dans le dossier de destination
    let final_name = resolve_conflict(&dest_dir_path, entry_name);
    let dest_path = dest_dir_path.join(&final_name);

    std::fs::rename(&src_path, &dest_path)?;

    Ok(())
}

/// T060 — Supprime un fichier ou dossier.
///
/// - `library_root` : chemin racine de la bibliothèque
/// - `path` : chemin relatif de l'entrée à supprimer
pub fn delete_entry(library_root: &Path, path: &str) -> Result<(), UploadError> {
    let full_path = build_safe_path(library_root, path)?;

    if !full_path.exists() {
        return Err(UploadError::NotFound(path.to_string()));
    }

    // Ne pas permettre la suppression de la racine
    if full_path == library_root {
        return Err(UploadError::PermissionDenied(
            "impossible de supprimer la racine de la bibliothèque".to_string(),
        ));
    }

    if full_path.is_dir() {
        std::fs::remove_dir_all(&full_path)?;
    } else {
        std::fs::remove_file(&full_path)?;
    }

    Ok(())
}

/// Retourne le dossier parent d'un path relatif, pour vérification de permissions.
pub fn parent_path(path: &str) -> String {
    parent_of(path)
}

// =============================================================================
// T067 — Tests
// =============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_upload_file_basic() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let data = b" contenu du livre ";
        upload_file(root, "", "book.epub", data).unwrap();

        let written = std::fs::read(root.join("book.epub")).unwrap();
        assert_eq!(written, data);
    }

    #[test]
    fn test_upload_file_in_subdir() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("Sci-Fi")).unwrap();
        std::fs::create_dir(root.join("Sci-Fi").join("Asimov")).unwrap();

        let data = b"Foundation";
        upload_file(root, "Sci-Fi/Asimov", "Foundation.epub", data).unwrap();

        let written = std::fs::read(root.join("Sci-Fi").join("Asimov").join("Foundation.epub")).unwrap();
        assert_eq!(written, data);
    }

    #[test]
    fn test_upload_file_conflict_suffix() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // Premier upload
        let data = b"original";
        upload_file(root, "", "Foundation.epub", data).unwrap();

        // Deuxième upload — doit créer Foundation_1.epub
        let data2 = b"copie1";
        upload_file(root, "", "Foundation.epub", data2).unwrap();

        assert!(root.join("Foundation.epub").exists());
        assert!(root.join("Foundation_1.epub").exists());

        // Troisième upload — doit créer Foundation_2.epub
        let data3 = b"copie2";
        upload_file(root, "", "Foundation.epub", data3).unwrap();

        assert!(root.join("Foundation_2.epub").exists());

        // Vérifier les contenus
        assert_eq!(std::fs::read(root.join("Foundation.epub")).unwrap(), data);
        assert_eq!(std::fs::read(root.join("Foundation_1.epub")).unwrap(), data2);
        assert_eq!(std::fs::read(root.join("Foundation_2.epub")).unwrap(), data3);
    }

    #[test]
    fn test_upload_file_conflict_no_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        upload_file(root, "", "README", b"v1").unwrap();
        upload_file(root, "", "README", b"v2").unwrap();

        assert!(root.join("README").exists());
        assert!(root.join("README_1").exists());
    }

    #[test]
    fn test_create_directory_basic() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        create_directory(root, "", "NouveauDossier").unwrap();
        assert!(root.join("NouveauDossier").is_dir());
    }

    #[test]
    fn test_create_directory_in_subdir() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("Sci-Fi")).unwrap();
        create_directory(root, "Sci-Fi", "Asimov").unwrap();
        assert!(root.join("Sci-Fi").join("Asimov").is_dir());
    }

    #[test]
    fn test_create_directory_already_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("Existant")).unwrap();

        let err = create_directory(root, "", "Existant").unwrap_err();
        assert!(matches!(err, UploadError::AlreadyExists(_)));
    }

    #[test]
    fn test_create_directory_parent_not_found() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = create_directory(root, "Inexistant", "Sub").unwrap_err();
        assert!(matches!(err, UploadError::NotFound(_)));
    }

    #[test]
    fn test_rename_entry_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::write(root.join("old_name.epub"), b"data").unwrap();

        rename_entry(root, "old_name.epub", "new_name.epub").unwrap();

        assert!(!root.join("old_name.epub").exists());
        assert!(root.join("new_name.epub").exists());
    }

    #[test]
    fn test_rename_entry_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("OldDir")).unwrap();
        std::fs::write(root.join("OldDir").join("book.epub"), b"data").unwrap();

        rename_entry(root, "OldDir", "NewDir").unwrap();

        assert!(!root.join("OldDir").exists());
        assert!(root.join("NewDir").is_dir());
        assert!(root.join("NewDir").join("book.epub").exists());
    }

    #[test]
    fn test_rename_entry_not_found() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = rename_entry(root, "inexistant.epub", "new.epub").unwrap_err();
        assert!(matches!(err, UploadError::NotFound(_)));
    }

    #[test]
    fn test_rename_entry_already_exists() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::write(root.join("a.epub"), b"data1").unwrap();
        std::fs::write(root.join("b.epub"), b"data2").unwrap();

        let err = rename_entry(root, "a.epub", "b.epub").unwrap_err();
        assert!(matches!(err, UploadError::AlreadyExists(_)));
    }

    #[test]
    fn test_move_entry_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("src_dir")).unwrap();
        std::fs::create_dir(root.join("dest_dir")).unwrap();
        std::fs::write(root.join("src_dir").join("book.epub"), b"data").unwrap();

        move_entry(root, "src_dir/book.epub", "dest_dir").unwrap();

        assert!(!root.join("src_dir").join("book.epub").exists());
        assert!(root.join("dest_dir").join("book.epub").exists());
    }

    #[test]
    fn test_move_entry_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::create_dir(root.join("dest")).unwrap();
        std::fs::create_dir(root.join("src").join("MySeries")).unwrap();
        std::fs::write(root.join("src").join("MySeries").join("v1.epub"), b"data").unwrap();

        move_entry(root, "src/MySeries", "dest").unwrap();

        assert!(!root.join("src").join("MySeries").exists());
        assert!(root.join("dest").join("MySeries").is_dir());
        assert!(root.join("dest").join("MySeries").join("v1.epub").exists());
    }

    #[test]
    fn test_move_entry_with_conflict() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::create_dir(root.join("dest")).unwrap();
        std::fs::write(root.join("src").join("book.epub"), b"src").unwrap();
        std::fs::write(root.join("dest").join("book.epub"), b"dest").unwrap();

        move_entry(root, "src/book.epub", "dest").unwrap();

        // Le fichier existant reste, le déplacé obtient un suffixe
        assert!(root.join("dest").join("book.epub").exists());
        assert!(root.join("dest").join("book_1.epub").exists());
        assert_eq!(std::fs::read(root.join("dest").join("book_1.epub")).unwrap(), b"src");
    }

    #[test]
    fn test_move_entry_not_found() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("dest")).unwrap();

        let err = move_entry(root, "inexistant.epub", "dest").unwrap_err();
        assert!(matches!(err, UploadError::NotFound(_)));
    }

    #[test]
    fn test_move_entry_dest_not_found() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::write(root.join("book.epub"), b"data").unwrap();

        let err = move_entry(root, "book.epub", "inexistant_dir").unwrap_err();
        assert!(matches!(err, UploadError::NotFound(_)));
    }

    #[test]
    fn test_move_entry_dir_into_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("parent")).unwrap();
        std::fs::create_dir(root.join("parent").join("child")).unwrap();

        let err = move_entry(root, "parent", "parent/child").unwrap_err();
        assert!(matches!(err, UploadError::InvalidPath(_)));
    }

    #[test]
    fn test_delete_entry_file() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::write(root.join("to_delete.epub"), b"data").unwrap();
        assert!(root.join("to_delete.epub").exists());

        delete_entry(root, "to_delete.epub").unwrap();
        assert!(!root.join("to_delete.epub").exists());
    }

    #[test]
    fn test_delete_entry_directory() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        std::fs::create_dir(root.join("to_delete")).unwrap();
        std::fs::write(root.join("to_delete").join("book.epub"), b"data").unwrap();

        delete_entry(root, "to_delete").unwrap();
        assert!(!root.join("to_delete").exists());
    }

    #[test]
    fn test_delete_entry_not_found() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = delete_entry(root, "inexistant.epub").unwrap_err();
        assert!(matches!(err, UploadError::NotFound(_)));
    }

    #[test]
    fn test_delete_entry_root_forbidden() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = delete_entry(root, "").unwrap_err();
        assert!(matches!(err, UploadError::PermissionDenied(_)));
    }

    // --- Tests de sécurité : path traversal ---

    #[test]
    fn test_path_traversal_dotdot() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // Tenter d'écrire avec .. dans le chemin
        let err = upload_file(root, "../../etc", "passwd", b"evil").unwrap_err();
        assert!(matches!(err, UploadError::InvalidPath(_)));
    }

    #[test]
    fn test_path_traversal_in_name() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        // Un nom contenant un slash est invalide
        let err = upload_file(root, "", "foo/bar", b"data").unwrap_err();
        assert!(matches!(err, UploadError::InvalidPath(_)));
    }

    #[test]
    fn test_absolute_path_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = upload_file(root, "/etc", "passwd", b"evil").unwrap_err();
        assert!(matches!(err, UploadError::InvalidPath(_)));
    }

    #[test]
    fn test_dotdot_as_name_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = rename_entry(root, "book.epub", "..").unwrap_err();
        assert!(matches!(err, UploadError::InvalidPath(_)));
    }

    #[test]
    fn test_dot_as_name_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = create_directory(root, "", ".").unwrap_err();
        assert!(matches!(err, UploadError::InvalidPath(_)));
    }

    #[test]
    fn test_empty_name_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = create_directory(root, "", "").unwrap_err();
        assert!(matches!(err, UploadError::InvalidPath(_)));
    }

    #[test]
    fn test_non_printable_char_rejected() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = upload_file(root, "", "bad\x00name", b"data").unwrap_err();
        assert!(matches!(err, UploadError::InvalidPath(_)));
    }

    #[test]
    fn test_file_too_large() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let data = vec![0u8; 200];
        let err = upload_file_with_limit(root, "", "big.bin", &data, 100).unwrap_err();
        assert!(matches!(err, UploadError::FileTooLarge(200, 100)));
    }

    #[test]
    fn test_upload_to_nonexistent_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();

        let err = upload_file(root, "Inexistant", "book.epub", b"data").unwrap_err();
        assert!(matches!(err, UploadError::NotFound(_)));
    }
}