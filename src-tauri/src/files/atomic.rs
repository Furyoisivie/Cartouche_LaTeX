// SPDX-License-Identifier: GPL-3.0-or-later
//! Écriture atomique (FS-05) : fichier temporaire `.<nom>.cartouche-tmp` dans
//! le même dossier, `fsync`, puis remplacement (`ReplaceFileW` sous Windows,
//! qui conserve ACL et attributs ; `rename` ailleurs). Réessais sur verrou de
//! partage Windows.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Nombre de nouvelles tentatives sur `ERROR_SHARING_VIOLATION`.
pub const SHARING_RETRIES: u32 = 5;
pub const SHARING_DELAY: Duration = Duration::from_millis(50);

pub fn temp_path_for(target: &Path) -> PathBuf {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "fichier".into());
    target.with_file_name(format!(".{name}.cartouche-tmp"))
}

/// Vrai si l'erreur est un verrou de partage (Windows : 32 ou 33).
pub fn is_sharing_violation(e: &std::io::Error) -> bool {
    cfg!(windows) && matches!(e.raw_os_error(), Some(32) | Some(33))
}

fn retry<T>(mut f: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    let mut attempt = 0;
    loop {
        match f() {
            Ok(v) => return Ok(v),
            Err(e) if is_sharing_violation(&e) && attempt < SHARING_RETRIES => {
                attempt += 1;
                std::thread::sleep(SHARING_DELAY);
            }
            Err(e) => return Err(e),
        }
    }
}

#[cfg(windows)]
fn replace(target: &Path, tmp: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows::Win32::Storage::FileSystem::{REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW};
    use windows::core::PCWSTR;
    if !target.exists() {
        return std::fs::rename(tmp, target);
    }
    // `ReplaceFileW` reçoit le chemin tel quel : au-delà de MAX_PATH, il faut la forme verbatim,
    // que `std::fs` ajoute d'elle-même mais que `resolve_in` retire (I-2).
    let w = |p: &Path| {
        crate::files::paths::to_verbatim(p)
            .as_os_str()
            .encode_wide()
            .chain(std::iter::once(0))
            .collect::<Vec<u16>>()
    };
    let t = w(target);
    let r = w(tmp);
    let res = unsafe {
        ReplaceFileW(
            PCWSTR(t.as_ptr()),
            PCWSTR(r.as_ptr()),
            PCWSTR::null(),
            REPLACEFILE_IGNORE_MERGE_ERRORS,
            None,
            None,
        )
    };
    match res {
        Ok(()) => Ok(()),
        Err(e) => {
            let code = (e.code().0 as u32) & 0xFFFF;
            // ERROR_UNABLE_TO_MOVE_REPLACEMENT(_2) : repli sur rename.
            if code == 1176 || code == 1177 {
                std::fs::rename(tmp, target)
            } else {
                Err(std::io::Error::from_raw_os_error(code as i32))
            }
        }
    }
}

#[cfg(not(windows))]
fn replace(target: &Path, tmp: &Path) -> std::io::Result<()> {
    // Conserve les permissions du fichier existant.
    if let Ok(meta) = std::fs::metadata(target) {
        let _ = std::fs::set_permissions(tmp, meta.permissions());
    }
    std::fs::rename(tmp, target)
}

/// Écrit `bytes` dans `target` de façon atomique.
pub fn write_atomic(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = temp_path_for(target);
    let res = (|| {
        let mut f = retry(|| {
            std::fs::OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(true)
                .open(&tmp)
        })?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        retry(|| replace(target, &tmp))
    })();
    if res.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    res
}

/// Copie atomique (PDF vers le dossier de la racine, CMP-13).
pub fn copy_atomic(src: &Path, dst: &Path) -> std::io::Result<()> {
    let bytes = std::fs::read(src)?;
    write_atomic(dst, &bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_replaces() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("chapitre 1.tex");
        write_atomic(&p, b"a").unwrap();
        write_atomic(&p, b"bb").unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"bb");
        assert!(!temp_path_for(&p).exists());
    }

    #[cfg(unix)]
    #[test]
    fn keeps_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.sh");
        std::fs::write(&p, b"1").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o750)).unwrap();
        write_atomic(&p, b"2").unwrap();
        assert_eq!(
            std::fs::metadata(&p).unwrap().permissions().mode() & 0o777,
            0o750
        );
    }
}
