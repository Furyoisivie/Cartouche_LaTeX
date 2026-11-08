// SPDX-License-Identifier: GPL-3.0-or-later
//! Fichiers (FS-01 à FS-13) au travers du projet ouvert, avec le watcher actif.

mod common;

use cartouche_lib::ipc::error::ErrorCode;
use cartouche_lib::ipc::events;
use cartouche_lib::ipc::types::*;
use common::*;

fn wreq(
    rel: &str,
    text: &str,
    enc: TextEncoding,
    eol: Eol,
    expected: Option<String>,
) -> WriteFileReq {
    WriteFileReq {
        rel: rel.into(),
        text: text.into(),
        encoding: enc,
        eol,
        expected_hash: expected,
        force: false,
        create: false,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn byte_for_byte_roundtrips() {
    for proj in ["cp1252", "crlf-bom"] {
        let e = env_with(proj);
        let dir = e.project_dir(proj);
        e.core.open_project(&dir.to_string_lossy()).unwrap();
        let before = std::fs::read(dir.join("main.tex")).unwrap();
        let p = e.core.require_project().unwrap();
        let c = cartouche_lib::files::read_file(&p.dir, "main.tex", None).unwrap();
        assert!(!c.text.contains('\r'));
        cartouche_lib::files::write_file(
            &p.dir,
            &wreq("main.tex", &c.text, c.encoding, c.eol, Some(c.hash.clone())),
            &e.core.selfw,
        )
        .unwrap();
        assert_eq!(
            std::fs::read(dir.join("main.tex")).unwrap(),
            before,
            "{proj} : aller-retour octet pour octet"
        );
        if proj == "cp1252" {
            assert_eq!(c.encoding, TextEncoding::Windows1252);
            assert!(c.text.contains("Café crème € et …"));
            // FS-04 : caractère non représentable.
            let err = cartouche_lib::files::write_file(
                &p.dir,
                &wreq("main.tex", "𝔸\n", c.encoding, c.eol, None),
                &e.core.selfw,
            )
            .unwrap_err();
            assert_eq!(err.code, ErrorCode::Encoding);
            assert_eq!(err.details.unwrap()["char"], "𝔸");
        } else {
            assert_eq!((c.encoding, c.eol), (TextEncoding::Utf8Bom, Eol::Crlf));
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn agent_write_is_external_self_write_is_not() {
    let e = env_with("simple");
    let dir = e.project_dir("simple");
    e.core.open_project(&dir.to_string_lossy()).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    let p = e.core.require_project().unwrap();
    let c = cartouche_lib::files::read_file(&p.dir, "main.tex", None).unwrap();
    let w = cartouche_lib::files::write_file(
        &p.dir,
        &wreq("main.tex", "v2\n", c.encoding, c.eol, Some(c.hash.clone())),
        &e.core.selfw,
    )
    .unwrap();
    let changes = || -> Vec<FsChange> {
        e.rec
            .of(events::FS_CHANGED)
            .into_iter()
            .flat_map(|v| serde_json::from_value::<FsChangedEvent>(v).unwrap().changes)
            .collect()
    };
    assert!(wait_for(|| changes().iter().any(|c| c.rel == "main.tex"), 3000).await);
    let mine = changes()
        .into_iter()
        .rfind(|c| c.rel == "main.tex")
        .unwrap();
    assert!(!mine.external, "auto-écriture marquée external: false");
    assert_eq!(mine.kind, FsChangeKind::Modified);
    e.rec.clear();
    // Écriture d'un agent : external, avec le hash disque.
    std::fs::write(dir.join("main.tex"), "agent\n").unwrap();
    assert!(
        wait_for(
            || changes().iter().any(|c| c.rel == "main.tex" && c.external),
            3000
        )
        .await
    );
    // L'éditeur (hash connu = w.hash) ne peut pas écraser l'agent.
    let err = cartouche_lib::files::write_file(
        &p.dir,
        &wreq("main.tex", "éditeur\n", c.encoding, c.eol, Some(w.hash)),
        &e.core.selfw,
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::Conflict);
    assert_eq!(
        std::fs::read_to_string(dir.join("main.tex")).unwrap(),
        "agent\n"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn paths_with_spaces_accents_and_long_names() {
    let e = env_with("spaces dir");
    let dir = e.project_dir("spaces dir");
    let info = e.core.open_project(&dir.to_string_lossy()).unwrap();
    assert!(!info.root_dir.starts_with("\\\\?\\"));
    assert_eq!(info.root.root_rel.as_deref(), Some("Mémoire 2026.tex"));
    assert_eq!(info.root.includes, vec!["chapitre 1.tex".to_string()]);
    let p = e.core.require_project().unwrap();
    // Chemin de plus de 260 caractères.
    let deep = format!(
        "{}/fichier très long.tex",
        (0..12)
            .map(|i| format!("dossier numéro {i:02} avec accents é"))
            .collect::<Vec<_>>()
            .join("/")
    );
    assert!(dir.join(&deep).to_string_lossy().len() > 260);
    let mut r = wreq(
        &deep,
        "\\section{Profond}\n",
        TextEncoding::Utf8,
        Eol::Lf,
        None,
    );
    r.create = true;
    cartouche_lib::files::write_file(&p.dir, &r, &e.core.selfw).unwrap();
    assert_eq!(
        cartouche_lib::files::read_file(&p.dir, &deep, None)
            .unwrap()
            .text,
        "\\section{Profond}\n"
    );
    // FS-12 : refus hors projet.
    assert_eq!(
        cartouche_lib::files::read_file(&p.dir, "../simple/main.tex", None)
            .unwrap_err()
            .code,
        ErrorCode::OutsideProject
    );
    // Binaire et taille.
    std::fs::write(dir.join("img.png"), b"\x89PNG\r\n\x1a\n\x00\x00").unwrap();
    assert_eq!(
        cartouche_lib::files::read_file(&p.dir, "img.png", None)
            .unwrap_err()
            .code,
        ErrorCode::Binary
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn tree_and_exclusions() {
    let e = env_with("multifile");
    let dir = e.project_dir("multifile");
    std::fs::create_dir_all(dir.join(".build")).unwrap();
    std::fs::write(dir.join(".build/main.aux"), "").unwrap();
    std::fs::write(dir.join("main.log"), "").unwrap();
    e.core.open_project(&dir.to_string_lossy()).unwrap();
    let t = e.core.file_tree().unwrap();
    let get = |r: &str| t.entries.iter().find(|x| x.rel == r).cloned();
    assert!(get("main.log").unwrap().excluded);
    assert!(get(".build").unwrap().excluded);
    assert!(!get("chapitres/intro.tex").unwrap().excluded);
    assert_eq!(get("refs.bib").unwrap().role, FileRole::Bib);
    assert_eq!(get("chapitres").unwrap().kind, EntryKind::Dir);
}
