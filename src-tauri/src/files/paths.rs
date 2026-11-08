// SPDX-License-Identifier: GPL-3.0-or-later
//! Chemins : `RelPath` (relatif au projet, `/`) et `AbsPath` (natif, sans `\\?\`).
//! Refus de tout chemin qui sort du projet après canonicalisation (FS-12).

use std::path::{Component, Path, PathBuf};

use crate::ipc::error::{ErrorCode, IpcError};

/// Chemin absolu affichable (sans préfixe `\\?\`).
pub fn display_abs(p: &Path) -> String {
    dunce::simplified(p).to_string_lossy().into_owned()
}

/// Comparaison de chemins (insensible à la casse sous Windows).
pub fn path_eq(a: &str, b: &str) -> bool {
    if cfg!(windows) {
        a.eq_ignore_ascii_case(b) || a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

/// Valide syntaxiquement un `RelPath` et le convertit en chemin natif relatif.
pub fn parse_rel(rel: &str) -> Result<PathBuf, IpcError> {
    let r = rel.replace('\\', "/");
    if r.is_empty() {
        return Err(IpcError::invalid("Chemin vide."));
    }
    if r.starts_with('/') || r.contains(':') && cfg!(windows) || Path::new(&r).is_absolute() {
        return Err(IpcError::new(
            ErrorCode::OutsideProject,
            format!("« {rel} » n'est pas un chemin relatif au projet."),
        ));
    }
    let mut out = PathBuf::new();
    for seg in r.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                return Err(IpcError::new(
                    ErrorCode::OutsideProject,
                    format!("« {rel} » sort du dossier du projet."),
                ));
            }
            s => out.push(s),
        }
    }
    if out.as_os_str().is_empty() {
        return Err(IpcError::invalid("Chemin vide."));
    }
    Ok(out)
}

/// Convertit un chemin absolu en `RelPath` s'il est dans `root` (déjà canonique).
pub fn to_rel(root: &Path, abs: &Path) -> Option<String> {
    let abs = dunce::simplified(abs);
    let root = dunce::simplified(root);
    let rel = if cfg!(windows) {
        let a = abs.to_string_lossy().replace('\\', "/");
        let r = root.to_string_lossy().replace('\\', "/");
        let r = r.trim_end_matches('/');
        if a.len() > r.len()
            && a[..r.len()].eq_ignore_ascii_case(r)
            && a.as_bytes()[r.len()] == b'/'
        {
            Some(a[r.len() + 1..].to_string())
        } else {
            None
        }
    } else {
        abs.strip_prefix(root)
            .ok()
            .map(|p| p.to_string_lossy().into_owned())
    }?;
    if rel.is_empty() {
        return None;
    }
    let rel = rel.replace('\\', "/");
    if Path::new(&rel)
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return None;
    }
    Some(rel)
}

/// Résout un `RelPath` dans `root` en refusant les sorties par lien
/// symbolique ou jonction. Le fichier peut ne pas exister (création) : le
/// plus proche ancêtre existant est canonicalisé.
pub fn resolve_in(root_canon: &Path, rel: &str) -> Result<PathBuf, IpcError> {
    let relp = parse_rel(rel)?;
    let joined = root_canon.join(&relp);
    // Ancêtre existant le plus proche.
    let mut existing = joined.clone();
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        match (existing.file_name(), existing.parent()) {
            (Some(n), Some(p)) => {
                tail.push(n.to_os_string());
                existing = p.to_path_buf();
            }
            _ => break,
        }
    }
    let canon = dunce::canonicalize(&existing)
        .map_err(|e| IpcError::io(&e, "Résolution du chemin impossible"))?;
    let root_c = dunce::canonicalize(root_canon).unwrap_or_else(|_| root_canon.to_path_buf());
    let inside = if cfg!(windows) {
        let c = canon.to_string_lossy().to_lowercase();
        let r = root_c.to_string_lossy().to_lowercase();
        c == r
            || c.starts_with(&format!("{}\\", r.trim_end_matches('\\')))
            || c.starts_with(&format!("{}/", r.trim_end_matches('/')))
    } else {
        canon.starts_with(&root_c)
    };
    if !inside {
        return Err(IpcError::new(
            ErrorCode::OutsideProject,
            format!("« {rel} » pointe hors du dossier du projet."),
        ));
    }
    let mut out = canon;
    for n in tail.into_iter().rev() {
        out.push(n);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rel_validation() {
        assert!(parse_rel("a/b.tex").is_ok());
        assert_eq!(
            parse_rel("../x").unwrap_err().code,
            ErrorCode::OutsideProject
        );
        assert_eq!(
            parse_rel("/etc/passwd").unwrap_err().code,
            ErrorCode::OutsideProject
        );
        assert_eq!(parse_rel("a/./b").unwrap(), PathBuf::from("a").join("b"));
    }

    #[test]
    fn resolve_rejects_symlink_escape() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("proj");
        let outside = d.path().join("dehors");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.tex"), "x").unwrap();
        let root = dunce::canonicalize(&root).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&outside, root.join("lien")).unwrap();
        #[cfg(unix)]
        assert_eq!(
            resolve_in(&root, "lien/secret.tex").unwrap_err().code,
            ErrorCode::OutsideProject
        );
        // Création d'un fichier dans un sous-dossier inexistant : accepté.
        let p = resolve_in(&root, "nouveau/dossier/x.tex").unwrap();
        assert!(p.starts_with(&root));
    }

    #[test]
    fn to_rel_works() {
        let root = Path::new("/p/proj");
        assert_eq!(
            to_rel(root, Path::new("/p/proj/a b/c.tex")).as_deref(),
            Some("a b/c.tex")
        );
        assert_eq!(to_rel(root, Path::new("/p/other/c.tex")), None);
        assert_eq!(to_rel(root, Path::new("/p/proj")), None);
    }
}
