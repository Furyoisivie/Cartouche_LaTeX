// SPDX-License-Identifier: GPL-3.0-or-later
//! Opérations de fichiers du projet (commandes 32 à 36), sans dépendance à Tauri.

pub mod atomic;
pub mod paths;
pub mod selfwrites;
pub mod textfile;

use std::path::Path;

use serde_json::json;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::*;
use selfwrites::SelfWrites;
use textfile::{DecodeError, decode, encode, hash_bytes};

/// Taille maximale lue par `fs_read_file`.
pub const MAX_READ: u64 = 20 * 1024 * 1024;

pub fn mtime_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn role_of(rel: &str, is_dir: bool) -> FileRole {
    if is_dir {
        return FileRole::Other;
    }
    let ext = rel.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "tex" | "ltx" | "latex" => FileRole::Tex,
        "bib" => FileRole::Bib,
        "sty" | "dtx" | "def" => FileRole::Sty,
        "cls" => FileRole::Cls,
        "png" | "jpg" | "jpeg" | "gif" | "svg" | "eps" | "tif" | "tiff" | "bmp" | "webp" => {
            FileRole::Image
        }
        "pdf" => FileRole::Pdf,
        "aux" | "log" | "fls" | "fdb_latexmk" | "synctex" | "gz" | "out" | "toc" | "lof"
        | "lot" | "bbl" | "blg" | "bcf" | "xml" | "idx" | "ind" | "ilg" | "nav" | "snm" | "vrb"
        | "xdv" => FileRole::Aux,
        _ => FileRole::Other,
    }
}

fn read_only(meta: &std::fs::Metadata) -> bool {
    meta.permissions().readonly()
}

/// Lit un fichier texte du projet.
pub fn read_file(
    root: &Path,
    rel: &str,
    forced: Option<TextEncoding>,
) -> Result<FileContent, IpcError> {
    let abs = paths::resolve_in(root, rel)?;
    let meta = std::fs::metadata(&abs).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => IpcError::not_found(format!("« {rel} »")),
        _ => IpcError::io(&e, format!("Lecture de « {rel} » impossible")),
    })?;
    if meta.is_dir() {
        return Err(IpcError::invalid(format!("« {rel} » est un dossier.")));
    }
    if meta.len() > MAX_READ {
        return Err(IpcError::new(
            ErrorCode::TooLarge,
            format!("« {rel} » dépasse 20 Mio."),
        ));
    }
    let bytes = std::fs::read(&abs)
        .map_err(|e| IpcError::io(&e, format!("Lecture de « {rel} » impossible")))?;
    let d = decode(&bytes, forced).map_err(|e| match e {
        DecodeError::Binary => IpcError::new(
            ErrorCode::Binary,
            format!("« {rel} » est un fichier binaire."),
        ),
        DecodeError::Encoding(m) => IpcError::new(
            ErrorCode::Encoding,
            format!("Décodage de « {rel} » impossible : {m}."),
        ),
    })?;
    Ok(FileContent {
        rel: rel.replace('\\', "/"),
        text: d.text,
        encoding: d.encoding,
        eol: d.eol,
        mixed_eol: d.mixed_eol,
        hash: hash_bytes(&bytes),
        mtime_ms: mtime_ms(&meta),
        size_bytes: meta.len(),
        read_only: read_only(&meta),
    })
}

/// Hash et mtime actuels du fichier sur le disque, s'il existe.
pub fn disk_state(abs: &Path) -> Option<(String, i64)> {
    let bytes = std::fs::read(abs).ok()?;
    let meta = std::fs::metadata(abs).ok()?;
    Some((hash_bytes(&bytes), mtime_ms(&meta)))
}

/// Écriture conditionnelle atomique (FS-04, FS-05, FS-06, FS-13).
pub fn write_file(
    root: &Path,
    req: &WriteFileReq,
    selfw: &SelfWrites,
) -> Result<WriteResult, IpcError> {
    let abs = paths::resolve_in(root, &req.rel)?;
    let exists = abs.exists();
    if !exists && !req.create {
        return Err(IpcError::not_found(format!("« {} »", req.rel)));
    }
    if exists {
        let meta = std::fs::metadata(&abs)?;
        if meta.is_dir() {
            return Err(IpcError::invalid(format!(
                "« {} » est un dossier.",
                req.rel
            )));
        }
        if read_only(&meta) {
            return Err(IpcError::new(
                ErrorCode::Io,
                format!(
                    "« {} » est en lecture seule : enregistrement refusé.",
                    req.rel
                ),
            ));
        }
        if !req.force
            && let Some(expected) = &req.expected_hash
            && let Some((disk_hash, disk_mtime)) = disk_state(&abs)
            && &disk_hash != expected
        {
            return Err(IpcError::new(
                ErrorCode::Conflict,
                format!("« {} » a été modifié sur le disque.", req.rel),
            )
            .with_details(json!({ "diskHash": disk_hash, "diskMtimeMs": disk_mtime })));
        }
    }
    let bytes = encode(&req.text, req.encoding, req.eol).map_err(|u| {
        IpcError::new(
            ErrorCode::Encoding,
            format!(
                "Le caractère « {} » (ligne {}) n'existe pas dans l'encodage du fichier.",
                u.ch, u.line
            ),
        )
        .with_details(json!({ "line": u.line, "column": u.column, "char": u.ch.to_string() }))
    })?;
    if let Some(parent) = abs.parent()
        && !parent.exists()
    {
        std::fs::create_dir_all(parent)
            .map_err(|e| IpcError::io(&e, "Création du dossier impossible"))?;
    }
    let hash = hash_bytes(&bytes);
    let rel = req.rel.replace('\\', "/");
    // Enregistré avant l'écriture : le watcher peut voir l'événement avant notre retour.
    selfw.record(&rel, Some(hash.clone()));
    atomic::write_atomic(&abs, &bytes)
        .map_err(|e| IpcError::io(&e, format!("Enregistrement de « {} » impossible", req.rel)))?;
    let meta = std::fs::metadata(&abs)?;
    Ok(WriteResult {
        hash,
        mtime_ms: mtime_ms(&meta),
        size_bytes: meta.len(),
    })
}

pub fn entry_for(root: &Path, rel: &str, excluded: bool) -> Result<FsEntry, IpcError> {
    let abs = paths::resolve_in(root, rel)?;
    let meta = std::fs::metadata(&abs)?;
    Ok(FsEntry {
        rel: rel.replace('\\', "/"),
        kind: if meta.is_dir() {
            EntryKind::Dir
        } else {
            EntryKind::File
        },
        size_bytes: if meta.is_dir() { 0 } else { meta.len() },
        mtime_ms: mtime_ms(&meta),
        role: role_of(rel, meta.is_dir()),
        excluded,
    })
}

pub fn create(
    root: &Path,
    rel: &str,
    kind: EntryKind,
    selfw: &SelfWrites,
) -> Result<FsEntry, IpcError> {
    let abs = paths::resolve_in(root, rel)?;
    if abs.exists() {
        return Err(IpcError::new(
            ErrorCode::Exists,
            format!("« {rel} » existe déjà."),
        ));
    }
    selfw.record(rel, None);
    match kind {
        EntryKind::Dir => std::fs::create_dir_all(&abs)
            .map_err(|e| IpcError::io(&e, "Création du dossier impossible"))?,
        EntryKind::File => {
            if let Some(p) = abs.parent() {
                std::fs::create_dir_all(p)
                    .map_err(|e| IpcError::io(&e, "Création du dossier impossible"))?;
            }
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&abs)
                .map_err(|e| IpcError::io(&e, format!("Création de « {rel} » impossible")))?;
        }
    }
    entry_for(root, rel, false)
}

pub fn rename(root: &Path, from: &str, to: &str, selfw: &SelfWrites) -> Result<(), IpcError> {
    let a = paths::resolve_in(root, from)?;
    let b = paths::resolve_in(root, to)?;
    if !a.exists() {
        return Err(IpcError::not_found(format!("« {from} »")));
    }
    // Sous Windows, un changement de casse seule n'est pas un conflit.
    if b.exists() && !(cfg!(windows) && from.eq_ignore_ascii_case(to)) {
        return Err(IpcError::new(
            ErrorCode::Exists,
            format!("« {to} » existe déjà."),
        ));
    }
    if let Some(p) = b.parent() {
        std::fs::create_dir_all(p)?;
    }
    selfw.record(from, None);
    selfw.record(to, None);
    std::fs::rename(&a, &b).map_err(|e| IpcError::io(&e, "Renommage impossible"))
}

pub fn delete(root: &Path, rel: &str, selfw: &SelfWrites) -> Result<(), IpcError> {
    let abs = paths::resolve_in(root, rel)?;
    if !abs.exists() {
        return Err(IpcError::not_found(format!("« {rel} »")));
    }
    selfw.record(rel, None);
    match trash::delete(&abs) {
        Ok(()) => Ok(()),
        Err(e) => {
            // Pas de Corbeille disponible (Linux sans bureau, CI) : on refuse plutôt que de supprimer définitivement.
            Err(IpcError::new(
                ErrorCode::Io,
                format!("Mise à la Corbeille de « {rel} » impossible : {e}"),
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wreq(rel: &str, text: &str, expected: Option<String>) -> WriteFileReq {
        WriteFileReq {
            rel: rel.into(),
            text: text.into(),
            encoding: TextEncoding::Utf8,
            eol: Eol::Lf,
            expected_hash: expected,
            force: false,
            create: true,
        }
    }

    #[test]
    fn conflict_when_disk_changed() {
        let d = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(d.path()).unwrap();
        let sw = SelfWrites::new();
        let r1 = write_file(&root, &wreq("a.tex", "v1\n", None), &sw).unwrap();
        // Un agent modifie le fichier.
        std::fs::write(root.join("a.tex"), "agent\n").unwrap();
        let e = write_file(
            &root,
            &wreq("a.tex", "éditeur\n", Some(r1.hash.clone())),
            &sw,
        )
        .unwrap_err();
        assert_eq!(e.code, ErrorCode::Conflict);
        let det = e.details.unwrap();
        assert_eq!(det["diskHash"], hash_bytes(b"agent\n"));
        assert!(det["diskMtimeMs"].as_i64().unwrap() > 0);
        // Rien n'a été écrit.
        assert_eq!(
            std::fs::read_to_string(root.join("a.tex")).unwrap(),
            "agent\n"
        );
        // `force` écrit.
        let mut f = wreq("a.tex", "éditeur\n", Some(r1.hash));
        f.force = true;
        write_file(&root, &f, &sw).unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("a.tex")).unwrap(),
            "éditeur\n"
        );
    }

    #[test]
    fn not_found_without_create() {
        let d = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(d.path()).unwrap();
        let mut r = wreq("x.tex", "a", None);
        r.create = false;
        assert_eq!(
            write_file(&root, &r, &SelfWrites::new()).unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    #[test]
    fn records_self_write() {
        let d = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(d.path()).unwrap();
        let sw = SelfWrites::new();
        let r = write_file(&root, &wreq("s/a.tex", "x", None), &sw).unwrap();
        assert!(sw.is_self("s/a.tex", Some(&r.hash)));
    }

    #[test]
    fn readonly_refused() {
        let d = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(d.path()).unwrap();
        let p = root.join("ro.tex");
        std::fs::write(&p, "x").unwrap();
        let mut perm = std::fs::metadata(&p).unwrap().permissions();
        perm.set_readonly(true);
        std::fs::set_permissions(&p, perm).unwrap();
        let c = read_file(&root, "ro.tex", None).unwrap();
        assert!(c.read_only);
        // root ignore les permissions sous Unix ; le refus est fait par l'application.
        let e = write_file(&root, &wreq("ro.tex", "y", None), &SelfWrites::new()).unwrap_err();
        assert!(e.message.contains("lecture seule"));
    }

    #[test]
    fn create_rename_errors() {
        let d = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(d.path()).unwrap();
        let sw = SelfWrites::new();
        let e = create(&root, "d/n.tex", EntryKind::File, &sw).unwrap();
        assert_eq!(
            (e.kind, e.role, e.size_bytes),
            (EntryKind::File, FileRole::Tex, 0)
        );
        assert_eq!(
            create(&root, "d/n.tex", EntryKind::File, &sw)
                .unwrap_err()
                .code,
            ErrorCode::Exists
        );
        create(&root, "d/m.tex", EntryKind::File, &sw).unwrap();
        assert_eq!(
            rename(&root, "d/n.tex", "d/m.tex", &sw).unwrap_err().code,
            ErrorCode::Exists
        );
        rename(&root, "d/n.tex", "e/n.tex", &sw).unwrap();
        assert!(root.join("e/n.tex").exists());
        assert_eq!(
            rename(&root, "absent.tex", "z.tex", &sw).unwrap_err().code,
            ErrorCode::NotFound
        );
        assert_eq!(
            create(&root, "../x.tex", EntryKind::File, &sw)
                .unwrap_err()
                .code,
            ErrorCode::OutsideProject
        );
    }
}
