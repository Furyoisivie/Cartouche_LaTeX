// SPDX-License-Identifier: GPL-3.0-or-later
//! Résolution des exécutables : PATH + PATHEXT (crate `which`) puis
//! emplacements connus (TEX-04, TRM-04).

use std::path::{Path, PathBuf};

/// Système de fichiers abstrait (tests de la table de chemins, 7.3).
pub trait Fs: Send + Sync {
    fn is_file(&self, p: &Path) -> bool;
    fn is_dir(&self, p: &Path) -> bool;
}

pub struct RealFs;
impl Fs for RealFs {
    fn is_file(&self, p: &Path) -> bool {
        p.is_file()
    }
    fn is_dir(&self, p: &Path) -> bool {
        p.is_dir()
    }
}

/// Extensions candidates pour un nom sans extension.
pub fn exe_candidates(name: &str) -> Vec<String> {
    if cfg!(windows) {
        if Path::new(name).extension().is_some() {
            return vec![name.to_string()];
        }
        let pathext = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        let mut v: Vec<String> = pathext
            .split(';')
            .filter(|e| !e.is_empty())
            .map(|e| format!("{name}{}", e.to_ascii_lowercase()))
            .collect();
        // .exe en premier : un wrapper .exe est préféré à un .bat de même nom.
        v.sort_by_key(|c| !c.ends_with(".exe"));
        v
    } else {
        vec![name.to_string()]
    }
}

/// Cherche `name` dans un dossier donné.
pub fn find_in_dir(fs: &dyn Fs, dir: &Path, name: &str) -> Option<PathBuf> {
    exe_candidates(name)
        .into_iter()
        .map(|c| dir.join(c))
        .find(|p| fs.is_file(p))
}

/// Cherche `name` dans le PATH (ou un PATH fourni).
pub fn find_in_path(name: &str, path_var: Option<&std::ffi::OsStr>) -> Option<PathBuf> {
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let r = match path_var {
        Some(p) => which::which_in(name, Some(p), cwd),
        None => which::which(name),
    };
    r.ok().map(|p| dunce::simplified(&p).to_path_buf())
}

/// Vrai si le fichier doit être lancé via `cmd.exe` (.bat, .cmd).
pub fn needs_cmd(exe: &Path) -> bool {
    exe.extension()
        .map(|e| e.eq_ignore_ascii_case("bat") || e.eq_ignore_ascii_case("cmd"))
        .unwrap_or(false)
}

/// Variables d'environnement Windows développées dans un chemin connu (`%LOCALAPPDATA%`).
pub fn expand_env(p: &str) -> Option<PathBuf> {
    let mut out = String::new();
    let mut rest = p;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let j = after.find('%')?;
        let var = &after[..j];
        let val = std::env::var(var).ok().or_else(|| match var {
            "USERPROFILE" | "HOME" => dirs::home_dir().map(|h| h.to_string_lossy().into_owned()),
            "LOCALAPPDATA" => dirs::data_local_dir().map(|h| h.to_string_lossy().into_owned()),
            "APPDATA" => dirs::config_dir().map(|h| h.to_string_lossy().into_owned()),
            _ => None,
        })?;
        out.push_str(&val);
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    Some(PathBuf::from(out))
}

/// Résout un programme : chemin absolu existant, puis PATH, puis emplacements connus.
pub fn resolve_program(fs: &dyn Fs, program: &str, known: &[&str]) -> Option<PathBuf> {
    let p = Path::new(program);
    if p.is_absolute() {
        if fs.is_file(p) {
            return Some(p.to_path_buf());
        }
        // Chemin absolu sans extension sous Windows.
        let parent = p.parent()?;
        let name = p.file_name()?.to_string_lossy();
        return find_in_dir(fs, parent, &name);
    }
    if let Some(found) = find_in_path(program, None) {
        return Some(found);
    }
    for k in known {
        if let Some(path) = expand_env(k)
            && fs.is_file(&path)
        {
            return Some(path);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_cmd_detection() {
        assert!(needs_cmd(Path::new("C:/x/claude.cmd")));
        assert!(needs_cmd(Path::new("a.BAT")));
        assert!(!needs_cmd(Path::new("pdflatex.exe")));
    }

    #[test]
    fn expand() {
        // SAFETY: test monothread sur cette variable.
        unsafe { std::env::set_var("CARTOUCHE_TEST_DIR", "/opt/x") };
        assert_eq!(
            expand_env("%CARTOUCHE_TEST_DIR%/bin/a").unwrap(),
            PathBuf::from("/opt/x/bin/a")
        );
        assert!(expand_env("%CARTOUCHE_ABSENT_VAR_42%/a").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn finds_sh() {
        assert!(resolve_program(&RealFs, "sh", &[]).is_some());
        assert!(resolve_program(&RealFs, "cartouche-absent-binary", &[]).is_none());
    }
}
