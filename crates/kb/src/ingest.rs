// SPDX-License-Identifier: GPL-3.0-or-later
//! Scanners d'ingestion : parcourent un dossier et poussent chaque fichier
//! reconnu dans la base via `Kb::ingest`. Les parseurs sont volontairement
//! simples : un fichier = un document, titre = nom de fichier sans
//! extension. Les scanners sont idempotents par construction grâce à l'API
//! `ingest` (voir `Kb::ingest`).

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use walkdir::WalkDir;

use crate::{Document, IngestionSummary, Kb, KbError};

/// Normalise un chemin pour `source_path` : relatif à `root`, séparateur `/`,
/// sans préfixe `.` / `./`.
fn rel_path(root: &Path, p: &Path) -> String {
    let rel = p.strip_prefix(root).unwrap_or(p);
    rel.components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect::<Vec<_>>()
        .join("/")
}

fn file_stem_lossy(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn ext_eq_ci(p: &Path, want: &str) -> bool {
    p.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.eq_ignore_ascii_case(want))
        .unwrap_or(false)
}

/// Lit un fichier texte UTF-8, tolère les octets non-UTF-8 (lossy).
fn read_text(p: &Path) -> std::io::Result<String> {
    let bytes = std::fs::read(p)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Résultat interne commun à tous les scanners.
#[derive(Debug, Default)]
struct ScanResult {
    files: Vec<PathBuf>,
    errors: u64,
}

fn walk_files<F>(root: &Path, pick: F) -> ScanResult
where
    F: Fn(&Path) -> bool,
{
    let mut out = ScanResult::default();
    for entry in WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| !is_hidden_under(root, e.path()))
    {
        match entry {
            Ok(e) if e.file_type().is_file() && pick(e.path()) => {
                out.files.push(e.into_path());
            }
            Ok(_) => {}
            Err(_) => out.errors += 1,
        }
    }
    out
}

/// Vrai si l'un des composants **sous** `root` commence par `.` (dossier
/// caché unix). Le root lui-même peut commencer par `.` (c'est le cas d'un
/// tempdir Windows `\.tmpXXXX\`) sans que la descente soit bloquée.
fn is_hidden_under(root: &Path, p: &Path) -> bool {
    let rel = match p.strip_prefix(root) {
        Ok(r) => r,
        Err(_) => return false,
    };
    rel.components().any(|c| {
        c.as_os_str()
            .to_str()
            .map(|s| s.starts_with('.') && s != "." && s != "..")
            .unwrap_or(false)
    })
}

// -------------------------------------------------------------- .cwl

/// Scanne un dossier à la recherche de `.cwl` (Command Word List). Chaque
/// fichier = un document. `meta.package` = nom de fichier sans extension.
pub fn ingest_cwl_folder(kb: &Kb, root: &Path) -> Result<IngestionSummary, KbError> {
    let scan = walk_files(root, |p| ext_eq_ci(p, "cwl"));
    let mut sum = IngestionSummary {
        errors: scan.errors,
        ..IngestionSummary::default()
    };
    for p in &scan.files {
        match import_one(kb, root, p, "cwl", &[]) {
            Ok(was_new) => {
                if was_new {
                    sum.added += 1;
                } else {
                    sum.skipped_same += 1;
                }
            }
            Err(e) => {
                tracing::warn!("ingest cwl {}: {}", p.display(), e);
                sum.errors += 1;
            }
        }
    }
    Ok(sum)
}

// -------------------------------------------------------------- .sty

/// Scanne un dossier à la recherche de `.sty` (styles LaTeX utilisateur).
/// `meta.kind=user-style`. Les paquets de distribution TeX (sous
/// `texmf-dist`) ont tendance à être beaucoup plus volumineux : les scanner
/// ici reste possible, c'est au caller de choisir le bon `root`.
pub fn ingest_sty_folder(kb: &Kb, root: &Path) -> Result<IngestionSummary, KbError> {
    let scan = walk_files(root, |p| ext_eq_ci(p, "sty"));
    let mut sum = IngestionSummary {
        errors: scan.errors,
        ..IngestionSummary::default()
    };
    for p in &scan.files {
        match import_one(kb, root, p, "sty", &[("kind", "user-style")]) {
            Ok(was_new) => {
                if was_new {
                    sum.added += 1;
                } else {
                    sum.skipped_same += 1;
                }
            }
            Err(e) => {
                tracing::warn!("ingest sty {}: {}", p.display(), e);
                sum.errors += 1;
            }
        }
    }
    Ok(sum)
}

// -------------------------------------------------------------- doc paquets

/// Scanne un dossier de documentation de paquet LaTeX. Fichiers reconnus :
/// `README`, `*.txt`, `*.md`, `*.tex`. `meta.package` = nom du dossier qui
/// contient le fichier (1er niveau sous `root`).
pub fn ingest_package_docs(kb: &Kb, root: &Path) -> Result<IngestionSummary, KbError> {
    let scan = walk_files(root, is_doc_file);
    let mut sum = IngestionSummary {
        errors: scan.errors,
        ..IngestionSummary::default()
    };
    for p in &scan.files {
        let pkg_name = top_folder(root, p);
        let meta: Vec<(&str, &str)> = match pkg_name.as_deref() {
            Some(n) => vec![("package", n)],
            None => Vec::new(),
        };
        match import_one(kb, root, p, "package_doc", &meta) {
            Ok(was_new) => {
                if was_new {
                    sum.added += 1;
                } else {
                    sum.skipped_same += 1;
                }
            }
            Err(e) => {
                tracing::warn!("ingest package_doc {}: {}", p.display(), e);
                sum.errors += 1;
            }
        }
    }
    Ok(sum)
}

fn is_doc_file(p: &Path) -> bool {
    if ext_eq_ci(p, "md") || ext_eq_ci(p, "txt") || ext_eq_ci(p, "tex") {
        return true;
    }
    p.file_name()
        .and_then(|n| n.to_str())
        .map(|n| n.eq_ignore_ascii_case("README") || n.to_uppercase().starts_with("README"))
        .unwrap_or(false)
}

fn top_folder(root: &Path, file: &Path) -> Option<String> {
    let rel = file.strip_prefix(root).ok()?;
    rel.components()
        .next()
        .and_then(|c| c.as_os_str().to_str())
        .filter(|s| *s != file.file_name().and_then(|n| n.to_str()).unwrap_or(""))
        .map(|s| s.to_string())
}

// -------------------------------------------------------------- dependencies

/// Scanne un dossier `dependencies/` : chaque `.md` avec front-matter YAML
/// devient un document, le front-matter est explosé en `doc_meta`. Les
/// fichiers sans front-matter sont acceptés aussi (ingérés comme `package_doc`
/// virtuel sous `source_kind=dependency`).
pub fn ingest_dependencies_folder(kb: &Kb, root: &Path) -> Result<IngestionSummary, KbError> {
    let scan = walk_files(root, |p| ext_eq_ci(p, "md"));
    let mut sum = IngestionSummary {
        errors: scan.errors,
        ..IngestionSummary::default()
    };
    for p in &scan.files {
        let text = match read_text(p) {
            Ok(t) => t,
            Err(_) => {
                sum.errors += 1;
                continue;
            }
        };
        let (front, body) = split_front_matter(&text);
        let meta_pairs: Vec<(String, String)> = front
            .into_iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        // Convertit en slice `&[(&str, &str)]` pour Document.meta.
        let meta_refs: Vec<(&str, &str)> = meta_pairs
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        let doc = Document {
            source_kind: "dependency",
            source_path: &rel_path(root, p),
            title: Some(&file_stem_lossy(p)),
            content: Cow::Borrowed(body),
            meta: Cow::Borrowed(&meta_refs),
        };
        // On ne peut pas appeler kb.ingest directement avec meta_refs qui
        // vit sur la pile de ce bloc : la méthode kb.ingest ne stocke pas
        // la slice au-delà de son retour, donc tout va bien.
        match kb.ingest(doc) {
            Ok(_) => sum.added += 1,
            Err(e) => {
                tracing::warn!("ingest dependency {}: {}", p.display(), e);
                sum.errors += 1;
            }
        }
    }
    Ok(sum)
}

/// Sépare un éventuel front-matter YAML (`---\n...\n---\n`) du corps.
/// Renvoie `(pairs, body)`. Front-matter minimal : `clef: valeur` sur une
/// seule ligne, pas de nesting ni de types complexes. Guillemets simples ou
/// doubles optionnels autour de la valeur, retirés.
pub fn split_front_matter(text: &str) -> (Vec<(&str, &str)>, &str) {
    // Tolère un BOM ou une ligne vide avant les `---`.
    let after_bom = text.strip_prefix('\u{feff}').unwrap_or(text);
    let trimmed_start = after_bom.trim_start_matches(['\r', '\n']);
    let (front, body) = match trimmed_start.strip_prefix("---\n") {
        Some(rest) => split_front_body(rest),
        None => match trimmed_start.strip_prefix("---\r\n") {
            Some(rest) => split_front_body(rest),
            None => return (Vec::new(), text),
        },
    };
    let pairs = parse_pairs(front);
    (pairs, body)
}

fn split_front_body(after_delim: &str) -> (&str, &str) {
    // Cherche le prochain `\n---` qui termine le front-matter.
    let end_patterns = ["\n---\n", "\n---\r\n", "\n---"];
    for pat in end_patterns {
        if let Some(idx) = after_delim.find(pat) {
            let front = &after_delim[..idx];
            let after = &after_delim[idx + pat.len()..];
            return (front, after.trim_start_matches(['\r', '\n']));
        }
    }
    // Pas de délimiteur fermant : on considère tout le reste comme front-matter.
    (after_delim, "")
}

fn parse_pairs(front: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    for line in front.lines() {
        let line = line.trim_end_matches('\r');
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let value = v.trim();
            let value = strip_quotes(value);
            if !key.is_empty() {
                out.push((key, value));
            }
        }
    }
    out
}

fn strip_quotes(s: &str) -> &str {
    let bytes = s.as_bytes();
    if bytes.len() >= 2 {
        let first = bytes[0];
        let last = bytes[bytes.len() - 1];
        if (first == b'"' && last == b'"') || (first == b'\'' && last == b'\'') {
            return &s[1..s.len() - 1];
        }
    }
    s
}

// -------------------------------------------------------------- helpers

fn import_one(
    kb: &Kb,
    root: &Path,
    p: &Path,
    source_kind: &str,
    extra_meta: &[(&str, &str)],
) -> Result<bool, KbError> {
    let text =
        read_text(p).map_err(|e| KbError::Invalid(format!("lecture {}: {e}", p.display())))?;
    let rel = rel_path(root, p);
    let stem = file_stem_lossy(p);
    let doc = Document {
        source_kind,
        source_path: &rel,
        title: Some(&stem),
        content: Cow::Owned(text),
        meta: Cow::Borrowed(extra_meta),
    };
    // Détecte « new » vs « same » par un second lookup : l'API `ingest`
    // retourne un id et masque le détail. On considère qu'un `ingest`
    // réussi = ajouté (on ne distingue pas « ajouté » et « mis à jour »
    // dans ce retour simple ; les deux sont des évolutions utiles). Pour
    // un vrai différentiel added/skipped_same, on compare le hash avant
    // d'ingérer.
    let (_, hash_new) = crate::canonical_hash_public(&doc.content);
    let was_present_identical = kb.is_present(source_kind, &rel, &hash_new)?;
    kb.ingest(doc)?;
    Ok(!was_present_identical)
}
