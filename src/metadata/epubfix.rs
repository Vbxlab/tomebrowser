//! Vérification et réparation des EPUB défectueux.
//!
//! Deux catégories de défauts courants sont gérés :
//! 1. balises croisées `<span class="first"><em>…</span>…</em>`
//! 2. une `</div>` manquante juste avant `</body>`
//!
//! Le vérificateur est un parseur XML minimal suffisant pour valider
//! l'équilibre des balises des entrées texte (xhtml/xml/opf/ncx).

use std::fs;
use std::io::{Read as _, Write as _};
use std::path::Path;
use zip::write::FileOptions;
use zip::ZipArchive;

/// Un problème détecté dans un EPUB.
#[derive(Debug, Clone, serde::Serialize)]
pub struct EpubIssue {
    pub entry: String,
    pub message: String,
    /// Vrai si une réparation automatique est disponible.
    pub fixable: bool,
}

const TEXT_EXTS: [&str; 4] = ["xhtml", "xml", "opf", "ncx"];

fn is_text_entry(name: &str) -> bool {
    if name == "mimetype" || name.starts_with("META-INF/") {
        return false;
    }
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    TEXT_EXTS.contains(&ext.as_str())
}

// --- Parseur XML minimal (équilibre des balises) ---

struct Node {
    name: String,
    pos: usize,
}

const VOID_ELEMENTS: [&str; 14] = [
    "br", "img", "meta", "link", "input", "hr", "col", "area", "base", "embed", "source", "track",
    "wbr", "param",
];

fn skip_comment(s: &str, i: &mut usize) {
    if let Some(end) = s[*i..].find("-->") {
        *i += end + 3;
    } else {
        *i = s.len();
    }
}

/// Vérifie l'équilibre des balises. Retourne `None` si OK,
/// sinon `Some((ligne, colonne, description))`.
fn check_xml_tags(content: &str) -> Option<(usize, usize, String)> {
    let bytes: Vec<char> = content.chars().collect();
    let mut i = 0usize;
    let mut stack: Vec<Node> = Vec::new();
    let line_of = |pos: usize, chars: &[char]| -> (usize, usize) {
        let mut line = 1usize;
        let mut col = 1usize;
        for c in &chars[..pos] {
            if *c == '\n' {
                line += 1;
                col = 1;
            } else {
                col += 1;
            }
        }
        (line, col)
    };

    while i < bytes.len() {
        if bytes[i] == '<' {
            if s_at(&bytes, i, "<!--") {
                skip_comment(content, &mut i);
                let mut ci = 0usize;
                let _ = &mut ci;
                // recalcule i depuis l'original du commentaire
                i = find_after(&bytes, i + 4, "-->").map(|e| e + 3).unwrap_or(bytes.len());
                continue;
            }
            if s_at(&bytes, i, "<!") || s_at(&bytes, i, "<?") {
                i = find_after(&bytes, i + 2, ">").map(|e| e + 1).unwrap_or(bytes.len());
                continue;
            }
            // balise fermante
            if s_at(&bytes, i, "</") {
                let end = find_after(&bytes, i, ">").unwrap_or(bytes.len());
                let name: String = bytes[i + 2..end].iter().collect::<String>().trim().to_string();
                match stack.pop() {
                    Some(n) if n.name.eq_ignore_ascii_case(&name) => {}
                    Some(n) => {
                        let (l, c) = line_of(i, &bytes);
                        return Some((l, c, format!("balise ne correspondant pas : attendu </{}>, trouvé </{}>", n.name, name)));
                    }
                    None => {
                        let (l, c) = line_of(i, &bytes);
                        return Some((l, c, format!("balise fermante orpheline </{}>", name)));
                    }
                }
                i = end + 1;
                continue;
            }
            // balise ouvrante
            let end = find_after(&bytes, i, ">").unwrap_or(bytes.len());
            if end >= bytes.len() {
                let (l, c) = line_of(i, &bytes);
                return Some((l, c, "balise non terminée".to_string()));
            }
            let self_closing = end > i && bytes[end - 1] == '/';
            let inner: String = bytes[i + 1..if self_closing { end - 1 } else { end }]
                .iter()
                .collect::<String>();
            let name: String = inner
                .split_whitespace()
                .next()
                .unwrap_or("")
                .to_string();
            let lname = name.trim_end_matches('/').trim().to_lowercase();
            if !self_closing && !VOID_ELEMENTS.contains(&lname.as_str()) {
                stack.push(Node { name, pos: i });
            }
            i = end + 1;
            continue;
        }
        i += 1;
    }

    if let Some(n) = stack.pop() {
        let (l, c) = line_of(n.pos, &bytes);
        // position de fin approximative : fin du contenu
        return Some((l, c, format!("<{}> jamais fermé", n.name)));
    }
    None
}

fn s_at(chars: &[char], i: usize, pat: &str) -> bool {
    pat.chars().enumerate().all(|(k, c)| chars.get(i + k) == Some(&c))
}

fn find_after(chars: &[char], from: usize, pat: &str) -> Option<usize> {
    let patc: Vec<char> = pat.chars().collect();
    let n = patc.len();
    if from + n > chars.len() {
        return None;
    }
    (from..=chars.len() - n).find(|&k| (0..n).all(|j| chars[k + j] == patc[j]))
}

// --- Réparations ---

/// Répare les balises croisées `<span class="first"><em>T</span>R</em>`
/// en `<span class="first"><em>T</em></span>R`.
fn fix_crossed_span_em(content: &str) -> Option<String> {
    const OPEN: &str = "<span class=\"first\"><em>";
    let mut out = String::with_capacity(content.len() + 64);
    let mut rest = content;
    let mut changed = false;
    while let Some(a) = rest.find(OPEN) {
        out.push_str(&rest[..a]);
        let after_open = a + OPEN.len();
        // T : jusqu'au prochain "</span>"
        let close_span = find_str(rest, "</span>", after_open)?;
        // il faut "</em>" après le </span>, sans balise entre les deux
        let close_em = find_str(rest, "</em>", close_span + 7)?;
        let between = &rest[close_span + 7..close_em];
        if between.contains('<') {
            // pas le motif attendu — on avance sans toucher
            out.push_str(&rest[a..close_span + 7]);
            rest = &rest[close_span + 7..];
            continue;
        }
        let text = &rest[after_open..close_span];
        out.push_str(OPEN);
        out.push_str(text);
        out.push_str("</em></span>");
        out.push_str(between);
        rest = &rest[close_em + 5..];
        changed = true;
    }
    out.push_str(rest);
    if changed {
        Some(out)
    } else {
        None
    }
}

fn find_str(hay: &str, pat: &str, from: usize) -> Option<usize> {
    if from > hay.len() {
        return None;
    }
    hay[from..].find(pat).map(|k| from + k)
}

/// Répare une `</div>` (ou `</ul>`) manquante : si le déséquilibre est 1,
/// insère la balise fermante avant `</body>`.
fn fix_missing_close(content: &str) -> Option<String> {
    for (tag, close) in [("div", "</div>"), ("ul", "</ul>"), ("ol", "</ol>")] {
        let open_pat = format!("<{}", tag);
        let opens = count_sub_str(content, &open_pat);
        let closes = count_sub_str(content, close);
        if closes + 1 == opens {
            if let Some(pos) = content.find("</body>") {
                let mut out = String::with_capacity(content.len() + close.len() + 8);
                out.push_str(&content[..pos]);
                out.push_str("  ");
                out.push_str(close);
                out.push('\n');
                out.push_str(&content[pos..]);
                return Some(out);
            }
        }
    }
    None
}

fn count_sub_str(hay: &str, pat: &str) -> usize {
    if pat.is_empty() {
        return 0;
    }
    let mut n = 0usize;
    let mut from = 0usize;
    while let Some(k) = hay[from..].find(pat) {
        n += 1;
        from += k + pat.len();
    }
    n
}

/// Recherche de problèmes dans un EPUB. Ne modifie rien.
pub fn check_epub(path: &Path) -> Result<Vec<EpubIssue>, String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("archive invalide: {e}"))?;
    let mut issues = Vec::new();
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if !is_text_entry(&name) {
            continue;
        }
        let mut content = String::new();
        entry.read_to_string(&mut content).map_err(|e| e.to_string())?;
        if let Some((line, col, msg)) = check_xml_tags(&content) {
            let fixable = fix_crossed_span_em(&content).is_some() || fix_missing_close(&content).is_some();
            issues.push(EpubIssue {
                entry: name,
                message: format!("ligne {line}, colonne {col} : {msg}"),
                fixable,
            });
        }
    }
    Ok(issues)
}

/// Répare un EPUB : sauvegarde l'original puis réécrit l'archive corrigée.
/// Retourne (nombre d'entrées réparées, problèmes restants).
pub fn fix_epub(path: &Path, library_root: &Path, backup_dir: &Path) -> Result<(usize, Vec<EpubIssue>), String> {
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("archive invalide: {e}"))?;

    let mut fixed_count = 0usize;
    let mut replacements: Vec<(usize, Vec<u8>)> = Vec::new();

    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if !is_text_entry(&name) {
            continue;
        }
        let mut content = String::new();
        entry.read_to_string(&mut content).map_err(|e| e.to_string())?;
        if check_xml_tags(&content).is_none() {
            continue;
        }
        let mut patched = content.clone();
        if let Some(p) = fix_crossed_span_em(&patched) {
            patched = p;
        }
        if let Some(p) = fix_missing_close(&patched) {
            patched = p;
        }
        if check_xml_tags(&patched).is_some() {
            continue; // réparation non concluante, on n'écrit pas
        }
        replacements.push((i, patched.into_bytes()));
    }

    if replacements.is_empty() {
        let remaining = check_epub(path)?;
        return Ok((0, remaining));
    }

    // Sauvegarde de l'original (miroir de l'arborescence sous backup_dir)
    let rel = path
        .strip_prefix(library_root)
        .unwrap_or(path);
    let backup_target = backup_dir.join(
        rel.components()
            .map(|c| c.as_os_str().to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join("/"),
    );
    if let Some(parent) = backup_target.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::copy(path, backup_target).map_err(|e| format!("sauvegarde: {e}"))?;

    // Réécriture de l'archive : mimetype en premier, stocké
    let tmp_path = path.with_extension("epub.tmp");
    let tmp = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
    let mut writer = zip::ZipWriter::new(tmp);
    let mut stored_first = false;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| e.to_string())?;
        let name = entry.name().to_string();
        if name == "mimetype" {
            writer
                .start_file(name, FileOptions::<'_, ()>::default().compression_method(zip::CompressionMethod::Stored))
                .map_err(|e| e.to_string())?;
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
            writer.write_all(&buf).map_err(|e| e.to_string())?;
            stored_first = true;
            continue;
        }
        if let Some((idx, bytes)) = replacements.iter().find(|(idx, _)| *idx == i) {
            let _ = idx;
            let opts = if stored_first || name.ends_with(".xhtml") || name.ends_with(".opf") || name.ends_with(".ncx") {
                FileOptions::<'_, ()>::default().compression_method(zip::CompressionMethod::Deflated)
            } else {
                FileOptions::<'_, ()>::default().compression_method(zip::CompressionMethod::Deflated)
            };
            writer.start_file(name.clone(), opts).map_err(|e| e.to_string())?;
            let _ = name;
            writer.write_all(bytes).map_err(|e| e.to_string())?;
            fixed_count += 1;
            continue;
        }
        let opts = FileOptions::<'_, ()>::default().compression_method(zip::CompressionMethod::Deflated);
        writer.start_file(name, opts).map_err(|e| e.to_string())?;
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).map_err(|e| e.to_string())?;
        writer.write_all(&buf).map_err(|e| e.to_string())?;
    }
    writer.finish().map_err(|e| e.to_string())?;
    drop(zip);
    fs::rename(&tmp_path, path).map_err(|e| format!("remplacement: {e}"))?;

    let remaining = check_epub(path)?;
    Ok((fixed_count, remaining))
}
