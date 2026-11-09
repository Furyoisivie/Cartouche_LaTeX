// SPDX-License-Identifier: GPL-3.0-or-later
//! Chemins : `RelPath` (relatif au projet, `/`) et `AbsPath` (natif, sans `\\?\`).
//! Refus de tout chemin qui sort du projet après canonicalisation (FS-12).

use std::path::{Component, Path, PathBuf};

use crate::ipc::error::{ErrorCode, IpcError};

/// Retire le préfixe verbatim Windows : `\\?\C:\x` devient `C:\x`, `\\?\UNC\srv\x` devient
/// `\\srv\x`. Contrairement à `dunce::simplified`, le préfixe est aussi retiré au-delà de 260
/// caractères (FS-11) : la bibliothèque standard de Rust le remet d'elle-même quand elle appelle
/// l'API Windows, les chemins longs restent donc utilisables. Sans effet hors de ces formes.
pub fn strip_verbatim_str(s: &str) -> std::borrow::Cow<'_, str> {
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}").into();
    }
    if let Some(rest) = s.strip_prefix(r"\\?\")
        && rest.len() >= 2
        && rest.as_bytes()[0].is_ascii_alphabetic()
        && rest.as_bytes()[1] == b':'
    {
        return rest.into();
    }
    s.into()
}

/// Forme verbatim d'un chemin absolu Windows, pour les appels directs à l'API Win32 (inverse de
/// `strip_verbatim_str`) : `C:\x` donne `\\?\C:\x`, `\\srv\x` donne `\\?\UNC\srv\x`.
/// Sous la forme verbatim, Windows ne convertit plus `/` en `\` : `C:\a\b/c` deviendrait un nom
/// invalide (erreur 123 de `ReplaceFileW`). Les séparateurs sont donc normalisés en `\`.
pub fn to_verbatim_str(s: &str) -> std::borrow::Cow<'_, str> {
    let b = s.as_bytes();
    if s.starts_with(r"\\?\") || s.starts_with(r"\\.\") {
        return s.into();
    }
    if b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && matches!(b[2], b'\\' | b'/') {
        return format!(r"\\?\{}", s.replace('/', r"\")).into();
    }
    if let Some(rest) = s.strip_prefix(r"\\") {
        return format!(r"\\?\UNC\{}", rest.replace('/', r"\")).into();
    }
    s.into()
}

/// `to_verbatim_str` sur un chemin (seulement sous Windows).
pub fn to_verbatim(p: &Path) -> PathBuf {
    if cfg!(windows)
        && let Some(s) = p.to_str()
    {
        return PathBuf::from(to_verbatim_str(s).as_ref());
    }
    p.to_path_buf()
}

/// `strip_verbatim_str` sur un chemin (seulement sous Windows).
pub fn strip_verbatim(p: &Path) -> PathBuf {
    if cfg!(windows)
        && let Some(s) = p.to_str()
    {
        return PathBuf::from(strip_verbatim_str(s).as_ref());
    }
    p.to_path_buf()
}

/// Canonicalisation homogène (I-2 de la revue) : `std::fs::canonicalize` puis retrait du préfixe
/// verbatim, quelle que soit la longueur. Deux chemins ainsi obtenus se comparent directement.
pub fn canonical(p: &Path) -> std::io::Result<PathBuf> {
    std::fs::canonicalize(p).map(|c| strip_verbatim(&c))
}

/// Chemin absolu affichable (sans préfixe `\\?\`, même au-delà de 260 caractères).
pub fn display_abs(p: &Path) -> String {
    strip_verbatim(p).to_string_lossy().into_owned()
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
    let abs = strip_verbatim(abs);
    let root = strip_verbatim(root);
    let (abs, root) = (abs.as_path(), root.as_path());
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
    // Formes homogènes des deux côtés : avec `dunce`, un chemin long gardait `\\?\` alors que la
    // racine courte ne l'avait pas, et la comparaison échouait (I-2).
    let canon =
        canonical(&existing).map_err(|e| IpcError::io(&e, "Résolution du chemin impossible"))?;
    let root_c = canonical(root_canon).unwrap_or_else(|_| strip_verbatim(root_canon));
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
    fn verbatim_prefix_stripped_at_any_length() {
        let long = format!(r"\\?\C:\Users\Jean Dupont\{}\main.tex", "d".repeat(300));
        assert_eq!(strip_verbatim_str(&long), &long[4..]);
        assert_eq!(
            strip_verbatim_str(r"\\?\UNC\serveur\partage\a.tex"),
            r"\\serveur\partage\a.tex"
        );
        // Aller-retour vers la forme verbatim (appels Win32 directs).
        assert_eq!(to_verbatim_str(&long[4..]), long);
        assert_eq!(
            to_verbatim_str(r"\\serveur\partage\a.tex"),
            r"\\?\UNC\serveur\partage\a.tex"
        );
        assert_eq!(to_verbatim_str(&long), long);
        assert_eq!(to_verbatim_str("relatif/x"), "relatif/x");
        // Séparateurs `/` normalisés : la forme verbatim ne les accepte pas (erreur 123).
        assert_eq!(
            to_verbatim_str(r"C:\Temp\proj/.cartouche/settings.json"),
            r"\\?\C:\Temp\proj\.cartouche\settings.json"
        );
        assert_eq!(to_verbatim_str("C:/a/b.tex"), r"\\?\C:\a\b.tex");
        assert_eq!(
            to_verbatim_str(r"\\serveur\partage/a.tex"),
            r"\\?\UNC\serveur\partage\a.tex"
        );
        // Formes non verbatim ou non disque : inchangées.
        for s in [r"C:\x", "/home/x", r"\\?\Volume{abc}\x", r"\\.\pipe\x"] {
            assert_eq!(strip_verbatim_str(s), s);
        }
    }

    /// FS-11 sous Windows : fichier au-delà de 260 caractères dans un projet court.
    #[cfg(windows)]
    #[test]
    fn long_paths_stay_inside_and_display_without_prefix() {
        let d = tempfile::tempdir().unwrap();
        let root = canonical(d.path()).unwrap();
        let mut rel = String::new();
        while rel.len() < 300 {
            rel.push_str("dossier-assez-long-é/");
        }
        rel.push_str("main.tex");
        let abs = resolve_in(&root, &rel).unwrap();
        std::fs::create_dir_all(abs.parent().unwrap()).unwrap();
        std::fs::write(&abs, "x").unwrap();
        assert!(abs.to_string_lossy().len() > 300);
        let again = resolve_in(&root, &rel).unwrap();
        assert!(!display_abs(&again).starts_with(r"\\?\"));
        assert_eq!(to_rel(&root, &again).as_deref(), Some(rel.as_str()));
        assert_eq!(std::fs::read_to_string(&again).unwrap(), "x");
        // Remplacement atomique (ReplaceFileW) sur ce chemin long.
        crate::files::atomic::write_atomic(&again, b"y").unwrap();
        assert_eq!(std::fs::read_to_string(&again).unwrap(), "y");
        // Racine donnée sous forme verbatim : même résultat.
        let vroot = std::fs::canonicalize(d.path()).unwrap();
        assert!(resolve_in(&vroot, &rel).is_ok());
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
