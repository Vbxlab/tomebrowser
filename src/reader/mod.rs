// Module reader — lecture de fichiers (EPUB, PDF, etc.)
// T026 : serve_file, détection content-type, anti path-traversal, range requests

use std::path::{Path, PathBuf};
use thiserror::Error;

/// Erreurs du module reader.
#[derive(Debug, Error)]
pub enum ReaderError {
    #[error("fichier introuvable: {0}")]
    NotFound(String),

    #[error("permission refusée (path traversal): {0}")]
    PermissionDenied(String),

    #[error("erreur IO: {0}")]
    IoError(String),
}

impl ReaderError {
    /// Code HTTP associé à l'erreur.
    pub fn status_code(&self) -> u16 {
        match self {
            ReaderError::NotFound(_) => 404,
            ReaderError::PermissionDenied(_) => 403,
            ReaderError::IoError(_) => 500,
        }
    }
}

impl From<std::io::Error> for ReaderError {
    fn from(e: std::io::Error) -> Self {
        match e.kind() {
            std::io::ErrorKind::NotFound => ReaderError::NotFound(e.to_string()),
            std::io::ErrorKind::PermissionDenied => ReaderError::PermissionDenied(e.to_string()),
            _ => ReaderError::IoError(e.to_string()),
        }
    }
}

/// Détecte le content-type MIME à partir de l'extension du nom de fichier.
pub fn detect_content_type(filename: &str) -> &'static str {
    let ext = filename.rsplit('.').next().map(|e| e.to_lowercase());
    match ext.as_deref() {
        Some("epub") => "application/epub+zip",
        Some("pdf") => "application/pdf",
        Some("cbz") => "application/vnd.comic+zip",
        Some("txt") => "text/plain; charset=utf-8",
        Some("mobi") => "application/x-mobipocket-ebook",
        Some("html") | Some("htm") => "text/html; charset=utf-8",
        Some("css") => "text/css; charset=utf-8",
        Some("js") => "application/javascript",
        Some("json") => "application/json",
        Some("png") => "image/png",
        Some("jpg") | Some("jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("svg") => "image/svg+xml",
        Some("webp") => "image/webp",
        Some("woff") => "font/woff",
        Some("woff2") => "font/woff2",
        _ => "application/octet-stream",
    }
}

/// Résultat de la lecture d'un fichier : contenu binaire + content-type.
#[derive(Debug)]
pub struct ServedFile {
    pub data: Vec<u8>,
    pub content_type: &'static str,
    pub filename: String,
    pub size: u64,
}

/// Lit un fichier de la bibliothèque et retourne son contenu + content-type.
///
/// - `library_root` : chemin racine de la bibliothèque
/// - `file_path` : chemin relatif demandé (ex: "Sci-Fi/Asimov/Foundation.epub")
///
/// Vérifie que le path résolu reste dans `library_root` (anti path-traversal).
pub fn serve_file(library_root: &Path, file_path: &str) -> Result<ServedFile, ReaderError> {
    // Construire le chemin complet en nettoyant le path demandé
    let cleaned = file_path.trim_start_matches('/').trim_end_matches('/');
    let full_path: PathBuf = if cleaned.is_empty() {
        library_root.to_path_buf()
    } else {
        library_root.join(cleaned)
    };

    // Sécurité : vérifier que le path canonique reste sous library_root
    let canonical_root = library_root.canonicalize().map_err(|e| {
        ReaderError::IoError(format!("racine bibliothèque invalide: {e}"))
    })?;

    let canonical_file = match full_path.canonicalize() {
        Ok(p) => p,
        Err(_) => return Err(ReaderError::NotFound(file_path.to_string())),
    };

    if !canonical_file.starts_with(&canonical_root) {
        return Err(ReaderError::PermissionDenied(file_path.to_string()));
    }

    // Vérifier que c'est un fichier (pas un dossier)
    if !canonical_file.is_file() {
        return Err(ReaderError::NotFound(file_path.to_string()));
    }

    let filename = canonical_file
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();

    let metadata = std::fs::metadata(&canonical_file)?;
    let size = metadata.len();

    let content_type = detect_content_type(&filename);

    let data = std::fs::read(&canonical_file)?;

    Ok(ServedFile {
        data,
        content_type,
        filename,
        size,
    })
}

/// Calcule le chemin parent d'un path relatif (pour le bouton "retour").
///
/// Ex: "Sci-Fi/Asimov/Foundation.epub" → "Sci-Fi/Asimov"
///     "Sci-Fi" → ""
pub fn parent_path(path: &str) -> String {
    let cleaned = path.trim_start_matches('/').trim_end_matches('/');
    if cleaned.is_empty() {
        return String::new();
    }
    match cleaned.rsplit_once('/') {
        Some((parent, _)) => parent.to_string(),
        None => String::new(),
    }
}

/// Détermine le format de lecteur à utiliser selon l'extension.
pub fn detect_reader_format(filename: &str) -> &'static str {
    let ext = filename.rsplit('.').next().map(|e| e.to_lowercase());
    match ext.as_deref() {
        Some("epub") => "epub",
        Some("pdf") => "pdf",
        _ => "other",
    }
}

// --- Tests ---

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    /// Crée un répertoire temporaire et un fichier dedans.
    fn make_tmp_library() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("impossible de créer un tempdir");
        let dir_path = dir.path();

        // Créer une arborescence de test
        std::fs::create_dir_all(dir_path.join("Sci-Fi/Asimov")).unwrap();
        std::fs::write(dir_path.join("Sci-Fi/Asimov/Foundation.epub"), b"fake epub").unwrap();

        std::fs::create_dir_all(dir_path.join("Fantasy")).unwrap();
        let mut pdf_file = std::fs::File::create(dir_path.join("Fantasy/LotR.pdf")).unwrap();
        pdf_file.write_all(b"fake pdf content").unwrap();

        std::fs::write(dir_path.join("notes.txt"), b"some notes").unwrap();

        dir
    }

    #[test]
    fn test_detect_content_type_epub() {
        assert_eq!(detect_content_type("book.epub"), "application/epub+zip");
    }

    #[test]
    fn test_detect_content_type_pdf() {
        assert_eq!(detect_content_type("document.pdf"), "application/pdf");
    }

    #[test]
    fn test_detect_content_type_txt() {
        assert_eq!(detect_content_type("readme.txt"), "text/plain; charset=utf-8");
    }

    #[test]
    fn test_detect_content_type_cbz() {
        assert_eq!(
            detect_content_type("comic.cbz"),
            "application/vnd.comic+zip"
        );
    }

    #[test]
    fn test_detect_content_type_mobi() {
        assert_eq!(
            detect_content_type("book.mobi"),
            "application/x-mobipocket-ebook"
        );
    }

    #[test]
    fn test_detect_content_type_unknown() {
        assert_eq!(detect_content_type("file.xyz"), "application/octet-stream");
        assert_eq!(detect_content_type("noextension"), "application/octet-stream");
    }

    #[test]
    fn test_detect_content_type_case_insensitive() {
        assert_eq!(detect_content_type("Book.EPUB"), "application/epub+zip");
        assert_eq!(detect_content_type("DOC.PDF"), "application/pdf");
    }

    #[test]
    fn test_serve_file_epub() {
        let dir = make_tmp_library();
        let root = dir.path();

        let result = serve_file(root, "Sci-Fi/Asimov/Foundation.epub");
        assert!(result.is_ok());
        let file = result.unwrap();
        assert_eq!(file.content_type, "application/epub+zip");
        assert_eq!(file.filename, "Foundation.epub");
        assert_eq!(file.data, b"fake epub");
    }

    #[test]
    fn test_serve_file_pdf() {
        let dir = make_tmp_library();
        let root = dir.path();

        let result = serve_file(root, "Fantasy/LotR.pdf");
        assert!(result.is_ok());
        let file = result.unwrap();
        assert_eq!(file.content_type, "application/pdf");
        assert_eq!(file.data, b"fake pdf content");
    }

    #[test]
    fn test_serve_file_txt() {
        let dir = make_tmp_library();
        let root = dir.path();

        let result = serve_file(root, "notes.txt");
        assert!(result.is_ok());
        let file = result.unwrap();
        assert_eq!(file.content_type, "text/plain; charset=utf-8");
    }

    #[test]
    fn test_serve_file_not_found() {
        let dir = make_tmp_library();
        let root = dir.path();

        let result = serve_file(root, "nonexistent.epub");
        assert!(matches!(result, Err(ReaderError::NotFound(_))));
    }

    #[test]
    fn test_serve_file_path_traversal_passwd() {
        let dir = make_tmp_library();
        let root = dir.path();

        // Tentative classique de path traversal
        let result = serve_file(root, "../../etc/passwd");
        assert!(
            matches!(result, Err(ReaderError::PermissionDenied(_)) | Err(ReaderError::NotFound(_))),
            "Le path traversal doit être bloqué (got: {:?})",
            result
        );
    }

    #[test]
    fn test_serve_file_path_traversal_double_dot() {
        let dir = make_tmp_library();
        let root = dir.path();

        // Autre tentative : remonter puis redescendre
        let result = serve_file(root, "Sci-Fi/../../../etc/passwd");
        assert!(
            matches!(result, Err(ReaderError::PermissionDenied(_)) | Err(ReaderError::NotFound(_))),
            "Le path traversal doit être bloqué (got: {:?})",
            result
        );
    }

    #[test]
    fn test_serve_file_directory_not_file() {
        let dir = make_tmp_library();
        let root = dir.path();

        let result = serve_file(root, "Sci-Fi");
        assert!(matches!(result, Err(ReaderError::NotFound(_))));
    }

    #[test]
    fn test_detect_reader_format() {
        assert_eq!(detect_reader_format("book.epub"), "epub");
        assert_eq!(detect_reader_format("doc.pdf"), "pdf");
        assert_eq!(detect_reader_format("file.txt"), "other");
        assert_eq!(detect_reader_format("image.png"), "other");
    }

    #[test]
    fn test_parent_path() {
        assert_eq!(parent_path("Sci-Fi/Asimov/Foundation.epub"), "Sci-Fi/Asimov");
        assert_eq!(parent_path("Sci-Fi"), "");
        assert_eq!(parent_path(""), "");
        assert_eq!(parent_path("/Sci-Fi/Asimov/"), "Sci-Fi");
    }
}