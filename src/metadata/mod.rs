// T052 — Extraction de métadonnées (EPUB, PDF)
// T053 — Scan périodique de la bibliothèque

pub mod epubfix;

use crate::db::Database;
use crate::models::Metadata;
use std::path::{Path, PathBuf};
use thiserror::Error;

/// Erreurs liées à l'extraction de métadonnées.
#[derive(Debug, Error)]
pub enum MetadataError {
    #[error("erreur IO: {0}")]
    IoError(#[from] std::io::Error),
    #[error("erreur de parsing: {0}")]
    ParseError(String),
    #[error("format non supporté: {0}")]
    UnsupportedFormat(String),
}

/// Extrait les métadonnées d'un fichier EPUB.
///
/// Récupère le titre, l'auteur et la description depuis les métadonnées Dublin Core.
/// Si une couverture est présente, elle est extraite et sauvegardée dans `./cache/covers/`.
pub fn extract_epub_metadata(path: &Path) -> Result<Metadata, MetadataError> {
    let mut doc = epub::doc::EpubDoc::new(path)
        .map_err(|e| MetadataError::ParseError(format!("EPUB invalide: {e}")))?;

    let file_path = path.to_path_buf();

    // Titre — depuis mdata("title") ou get_title()
    let title = doc.get_title().or_else(|| {
        doc.mdata("title").map(|item| item.value.clone())
    });

    // Auteur — depuis mdata("creator")
    let author = doc.mdata("creator").map(|item| item.value.clone());

    // Description — depuis mdata("description")
    let description = doc.mdata("description").map(|item| item.value.clone());

    // Couverture — extraction de l'image de couverture
    let cover_path = extract_epub_cover(path, &mut doc);

    Ok(Metadata {
        id: 0,
        file_path,
        title,
        author,
        description,
        cover_path,
    })
}

/// Extrait l'image de couverture d'un EPUB et la sauvegarde dans `./cache/covers/`.
/// Retourne le chemin relatif du fichier de couverture si successful.
fn extract_epub_cover(
    original_path: &Path,
    doc: &mut epub::doc::EpubDoc<std::io::BufReader<std::fs::File>>,
) -> Option<PathBuf> {
    let (cover_data, _mime) = doc.get_cover()?;

    // Créer le dossier cache s'il n'existe pas
    let cache_dir = PathBuf::from("./cache/covers");
    if std::fs::create_dir_all(&cache_dir).is_err() {
        tracing::warn!("Impossible de créer le dossier cache/covers");
        return None;
    }

    // Nom du fichier de couverture basé sur le nom du fichier EPUB
    let stem = original_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "unknown".to_string());

    // Déterminer l'extension selon le mime type
    let ext = match _mime.as_str() {
        s if s.contains("png") => "png",
        s if s.contains("jpeg") || s.contains("jpg") => "jpg",
        s if s.contains("gif") => "gif",
        s if s.contains("webp") => "webp",
        s if s.contains("svg") => "svg",
        _ => "png",
    };

    let cover_filename = format!("{}.{}", stem, ext);
    let cover_path = cache_dir.join(&cover_filename);

    if let Err(e) = std::fs::write(&cover_path, &cover_data) {
        tracing::warn!("Impossible de sauvegarder la couverture {}: {}", cover_path.display(), e);
        return None;
    }

    tracing::debug!("Couverture extraite: {}", cover_path.display());
    Some(cover_path)
}

/// Extrait les métadonnées d'un fichier PDF.
///
/// Récupère le titre et l'auteur depuis l'Info dictionary du PDF.
pub fn extract_pdf_metadata(path: &Path) -> Result<Metadata, MetadataError> {
    let doc = lopdf::Document::load(path)
        .map_err(|e| MetadataError::ParseError(format!("PDF invalide: {e}")))?;

    let file_path = path.to_path_buf();

    // Accéder à l'Info dictionary du trailer
    let title = doc.trailer.get(b"Info").ok().and_then(|info_ref| {
        info_ref.as_reference().ok()
    }).and_then(|info_id| {
        doc.get_object(info_id).ok()
    }).and_then(|info_obj| {
        info_obj.as_dict().ok()
    }).and_then(|info_dict| {
        info_dict.get(b"Title").ok()
    }).and_then(|title_obj| {
        title_obj.as_string().ok().map(|s| s.to_string())
    });

    let author = doc.trailer.get(b"Info").ok().and_then(|info_ref| {
        info_ref.as_reference().ok()
    }).and_then(|info_id| {
        doc.get_object(info_id).ok()
    }).and_then(|info_obj| {
        info_obj.as_dict().ok()
    }).and_then(|info_dict| {
        info_dict.get(b"Author").ok()
    }).and_then(|author_obj| {
        author_obj.as_string().ok().map(|s| s.to_string())
    });

    // PDF n'a pas de couverture extraite automatiquement avec lopdf
    Ok(Metadata {
        id: 0,
        file_path,
        title,
        author,
        description: None,
        cover_path: None,
    })
}

/// Extrait les métadonnées d'un fichier selon son format.
///
/// - EPUB : extraction complète (titre, auteur, description, couverture)
/// - PDF : extraction depuis l'Info dictionary (titre, auteur)
/// - Autres formats : retourne juste le nom du fichier comme titre
pub fn extract_metadata(path: &Path) -> Result<Metadata, MetadataError> {
    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_lowercase())
        .unwrap_or_default();

    match ext.as_str() {
        "epub" => extract_epub_metadata(path),
        "pdf" => extract_pdf_metadata(path),
        _ => {
            // Pour les autres formats, on retourne juste le nom du fichier
            let name = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            Ok(Metadata {
                id: 0,
                file_path: path.to_path_buf(),
                title: Some(name),
                author: None,
                description: None,
                cover_path: None,
            })
        }
    }
}

// --- T053 : Scan de bibliothèque ---

/// Rapport de scan de la bibliothèque.
#[derive(Debug, Clone)]
pub struct ScanReport {
    pub files_scanned: usize,
    pub metadata_extracted: usize,
    pub errors: Vec<String>,
}

/// Erreurs de scan.
#[derive(Debug, Error)]
pub enum ScanError {
    #[error("erreur IO: {0}")]
    IoError(#[from] std::io::Error),
    #[error("erreur base de données: {0}")]
    DatabaseError(String),
}

/// Parcourt récursivement la bibliothèque et extrait les métadonnées de chaque fichier.
pub fn scan_library(root: &Path, db: &dyn Database) -> Result<ScanReport, ScanError> {
    let mut report = ScanReport {
        files_scanned: 0,
        metadata_extracted: 0,
        errors: Vec::new(),
    };

    scan_directory(root, root, db, &mut report)?;

    tracing::info!(
        "Scan terminé: {} fichiers scannés, {} métadonnées extraites, {} erreurs",
        report.files_scanned,
        report.metadata_extracted,
        report.errors.len()
    );

    // Vérification / réparation des EPUB défectueux
    match check_and_fix_library(root, db) {
        Ok((issues, fixed)) => {
            if fixed > 0 {
                tracing::info!("EPUB réparés automatiquement: {fixed}");
            }
            if let Ok(json) = serde_json::to_string(&issues) {
                if let Err(e) = db.set_setting("epub_issues", &json) {
                    tracing::warn!("Impossible de stocker les problèmes EPUB: {e}");
                }
            }
        }
        Err(e) => {
            tracing::warn!("Vérification EPUB: {e}");
        }
    }

    Ok(report)
}

/// Vérifie tous les EPUB de la bibliothèque. Si le réglage `epub_autofix`
/// est "1", répare automatiquement ; sinon enregistre seulement les problèmes
/// (visibles + corrigeables depuis le panneau d'administration).
fn check_and_fix_library(
    root: &Path,
    db: &dyn Database,
) -> Result<(Vec<serde_json::Value>, usize), Box<dyn std::error::Error + Send + Sync>> {
    let autofix =
        db.get_setting("epub_autofix").ok().flatten().as_deref() == Some("1");
    let backup_dir = root.join(".fix-backups");
    let mut all: Vec<serde_json::Value> = Vec::new();
    let mut total_fixed = 0usize;
    let mut reported_files = 0usize; // garde-fou : 100 fichiers max dans le rapport

    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().to_string();
            let path = entry.path();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if !path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("epub"))
                .unwrap_or(false)
            {
                continue;
            }
            if reported_files >= 100 {
                continue;
            }

            // PDF — on vérifie seulement que le fichier est lisible
            if path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.eq_ignore_ascii_case("pdf"))
                .unwrap_or(false)
            {
                if lopdf::Document::load(&path).is_err() {
                    reported_files += 1;
                    let rel = path
                        .strip_prefix(root)
                        .unwrap_or(&path)
                        .to_string_lossy()
                        .to_string();
                    all.push(serde_json::json!({
                        "path": rel,
                        "message": "PDF corrompu ou illisible (non réparable)",
                        "fixable": false,
                    }));
                }
                continue;
            }

            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .to_string();

            let (fixed, remaining) = if autofix {
                match epubfix::fix_epub(&path, root, &backup_dir) {
                    Ok(r) => r,
                    Err(e) => {
                        reported_files += 1;
                        all.push(serde_json::json!({"path": rel, "message": format!("archive corrompue ({e})")}));
                        continue;
                    }
                }
            } else {
                (0usize, epubfix::check_epub(&path).unwrap_or_default())
            };
            total_fixed += fixed;

            if remaining.is_empty() {
                match epubfix::check_epub(&path) {
                    Err(e) if reported_files < 100 => {
                        reported_files += 1;
                        all.push(serde_json::json!({"path": rel, "message": format!("archive corrompue ({e})")}));
                    }
                    _ => {}
                }
                continue;
            }

            reported_files += 1;
            for issue in remaining {
                all.push(serde_json::json!({
                    "path": rel,
                    "entry": issue.entry,
                    "message": issue.message,
                    "fixable": issue.fixable,
                }));
            }
        }
    }
    Ok((all, total_fixed))
}

/// Fonction récursive pour parcourir les dossiers.
fn scan_directory(
    root: &Path,
    current: &Path,
    db: &dyn Database,
    report: &mut ScanReport,
) -> Result<(), ScanError> {
    let entries = std::fs::read_dir(current)?;

    for entry in entries {
        let entry = match entry {
            Ok(e) => e,
            Err(e) => {
                report.errors.push(format!("Erreur lecture entrée: {e}"));
                continue;
            }
        };

        let name = entry.file_name().to_string_lossy().to_string();

        // Ignorer les fichiers cachés
        if name.starts_with('.') {
            continue;
        }

        let path = entry.path();

        if path.is_dir() {
            // Récursion sur les sous-dossiers
            scan_directory(root, &path, db, report)?;
        } else {
            // Fichier — extraire les métadonnées si on connaît le format
            report.files_scanned += 1;

            let ext = path
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_lowercase())
                .unwrap_or_default();

            if ext == "epub" || ext == "pdf" {
                // Path relatif à la racine de la bibliothèque
                let rel_path = path.strip_prefix(root).unwrap_or(&path);

                match extract_metadata(&path) {
                    Ok(mut metadata) => {
                        // Le file_path dans Metadata doit être le path relatif
                        metadata.file_path = rel_path.to_path_buf();

                        if let Err(e) = db.set_metadata(&metadata) {
                            report.errors.push(format!(
                                "Erreur DB pour {}: {e}",
                                rel_path.display()
                            ));
                            tracing::warn!("Erreur DB métadonnées pour {}: {e}", rel_path.display());
                        } else {
                            report.metadata_extracted += 1;
                        }
                    }
                    Err(e) => {
                        report.errors.push(format!(
                            "Erreur extraction {}: {e}",
                            rel_path.display()
                        ));
                        tracing::warn!("Erreur extraction métadonnées pour {}: {e}", rel_path.display());
                    }
                }
            }
        }
    }

    Ok(())
}

/// Parse une durée depuis une string comme "15m", "1h", "30s", "2h".
/// Retourne la durée en secondes.
pub fn parse_duration(s: &str) -> Option<std::time::Duration> {
    let s = s.trim();
    if s.is_empty() {
        return None;
    }

    // Trouver le suffixe d'unité
    let (num_part, unit) = if s.ends_with("ms") {
        (&s[..s.len() - 2], "ms")
    } else if s.ends_with('s') {
        (&s[..s.len() - 1], "s")
    } else if s.ends_with('m') {
        (&s[..s.len() - 1], "m")
    } else if s.ends_with('h') {
        (&s[..s.len() - 1], "h")
    } else {
        // Pas de suffixe — secondes par défaut
        (s, "s")
    };

    let num: u64 = num_part.parse().ok()?;
    let millis = match unit {
        "ms" => num,
        "s" => num * 1000,
        "m" => num * 60 * 1000,
        "h" => num * 60 * 60 * 1000,
        _ => return None,
    };

    Some(std::time::Duration::from_millis(millis))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_metadata_text_file() {
        // Un fichier texte simple doit retourner juste le nom, pas d'erreur
        let tmp = tempfile::tempdir().unwrap();
        let file_path = tmp.path().join("mon_livre.txt");
        std::fs::write(&file_path, "contenu du fichier").unwrap();

        let metadata = extract_metadata(&file_path).unwrap();
        assert_eq!(metadata.title.as_deref(), Some("mon_livre"));
        assert!(metadata.author.is_none());
        assert!(metadata.description.is_none());
        assert!(metadata.cover_path.is_none());
    }

    #[test]
    fn test_extract_metadata_unknown_format() {
        let tmp = tempfile::tempdir().unwrap();
        let file_path = tmp.path().join("document.xyz");
        std::fs::write(&file_path, "donnees").unwrap();

        let metadata = extract_metadata(&file_path).unwrap();
        assert_eq!(metadata.title.as_deref(), Some("document"));
    }

    #[test]
    fn test_extract_metadata_no_extension() {
        let tmp = tempfile::tempdir().unwrap();
        let file_path = tmp.path().join("README");
        std::fs::write(&file_path, "readme").unwrap();

        let metadata = extract_metadata(&file_path).unwrap();
        assert_eq!(metadata.title.as_deref(), Some("README"));
    }

    #[test]
    fn test_parse_duration_minutes() {
        let dur = parse_duration("15m").unwrap();
        assert_eq!(dur, std::time::Duration::from_secs(15 * 60));
    }

    #[test]
    fn test_parse_duration_hours() {
        let dur = parse_duration("1h").unwrap();
        assert_eq!(dur, std::time::Duration::from_secs(60 * 60));
    }

    #[test]
    fn test_parse_duration_seconds() {
        let dur = parse_duration("30s").unwrap();
        assert_eq!(dur, std::time::Duration::from_secs(30));
    }

    #[test]
    fn test_parse_duration_seconds_no_suffix() {
        let dur = parse_duration("45").unwrap();
        assert_eq!(dur, std::time::Duration::from_secs(45));
    }

    #[test]
    fn test_parse_duration_invalid() {
        assert!(parse_duration("abc").is_none());
        assert!(parse_duration("").is_none());
    }
}