// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests déterministes des scanners d'ingestion (tranche C).
//! Les fixtures sont crées à la volée dans un tempdir pour isoler chaque
//! test et éviter les soucis de fins de ligne / UTF-8 avec OneDrive.

use std::fs;
use std::path::PathBuf;

use kb::ingest;
use kb::Kb;

fn write(path: &PathBuf, content: &str) {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).unwrap();
    }
    fs::write(path, content).unwrap();
}

/// Corpus réaliste minimal : 2 .cwl (tikz, graphicx), 1 .sty (iker), 1 doc
/// paquet README.md sous `tikz/`, et 2 fiches dependencies (tokio, rusqlite).
fn seed_corpus(root: &std::path::Path) {
    // cwl/
    write(
        &root.join("cwl/tikz.cwl"),
        "\\begin{tikzpicture}\n\\draw\n\\node[circle]\n\\end{tikzpicture}\n",
    );
    write(
        &root.join("cwl/graphicx.cwl"),
        "\\includegraphics[#1]{#2}\n\\includegraphics{#1}\n",
    );
    // sty utilisateur
    write(
        &root.join("sty/iker.sty"),
        "% iker.sty v1.0\n\\ProvidesPackage{iker}[2026/01/01 v1.0 macros Iker]\n\\usepackage{tikz}\n",
    );
    // doc paquet
    write(
        &root.join("docs/tikz/README.md"),
        "# tikz\n\nPackage pour les figures. Voir aussi `pgfplots`.\n",
    );
    write(
        &root.join("docs/graphicx/intro.tex"),
        "\\documentclass{article}\n\\usepackage{graphicx}\n",
    );
    // fiches dependencies
    write(
        &root.join("deps/tokio.md"),
        "---\nname: tokio\nkind: crate\nversion_pinned: 1.54.1\nlicense: MIT\nmaintained: true\nour_use: pty, ollama, http\ndecision: retenu\n---\n\nRuntime async multithreadé. Choix principal pour tout ce qui est I/O.\n",
    );
    write(
        &root.join("deps/rusqlite.md"),
        "---\nname: rusqlite\nkind: crate\nversion_pinned: 0.37\nlicense: MIT\nmaintained: true\nour_use: base de connaissances\ndecision: retenu\n---\n\nBinding SQLite complet (bundled), supporte FTS5 et load_extension.\n",
    );
}

#[test]
fn scanners_ingest_full_corpus() {
    let tmp = tempfile::tempdir().unwrap();
    seed_corpus(tmp.path());
    let kb = Kb::open_in_memory().unwrap();

    let a = ingest::ingest_cwl_folder(&kb, &tmp.path().join("cwl")).unwrap();
    assert_eq!(a.added, 2, "2 .cwl ajoutés");
    assert_eq!(a.errors, 0);

    let b = ingest::ingest_sty_folder(&kb, &tmp.path().join("sty")).unwrap();
    assert_eq!(b.added, 1);

    let c = ingest::ingest_package_docs(&kb, &tmp.path().join("docs")).unwrap();
    assert_eq!(c.added, 2, "README.md + intro.tex");

    let d = ingest::ingest_dependencies_folder(&kb, &tmp.path().join("deps")).unwrap();
    assert_eq!(d.added, 2);

    let s = kb.stats().unwrap();
    assert_eq!(s.documents, 7);
    let kinds: std::collections::HashMap<_, _> = s.by_source_kind.into_iter().collect();
    assert_eq!(kinds["cwl"], 2);
    assert_eq!(kinds["sty"], 1);
    assert_eq!(kinds["package_doc"], 2);
    assert_eq!(kinds["dependency"], 2);
}

#[test]
fn second_scan_is_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    seed_corpus(tmp.path());
    let kb = Kb::open_in_memory().unwrap();

    ingest::ingest_cwl_folder(&kb, &tmp.path().join("cwl")).unwrap();
    ingest::ingest_sty_folder(&kb, &tmp.path().join("sty")).unwrap();

    let a = ingest::ingest_cwl_folder(&kb, &tmp.path().join("cwl")).unwrap();
    assert_eq!(a.added, 0, "rien à ajouter la seconde fois");
    assert_eq!(a.skipped_same, 2);

    assert_eq!(kb.stats().unwrap().documents, 3);
}

#[test]
fn dependencies_meta_is_populated_from_frontmatter() {
    let tmp = tempfile::tempdir().unwrap();
    seed_corpus(tmp.path());
    let kb = Kb::open_in_memory().unwrap();
    ingest::ingest_dependencies_folder(&kb, &tmp.path().join("deps")).unwrap();

    // Cherche « tokio » et récupère ses métadonnées.
    let hits = kb.search_fts("async", 10).unwrap();
    assert_eq!(hits.len(), 1);
    let meta: std::collections::HashMap<_, _> = hits[0].meta.clone().into_iter().collect();
    assert_eq!(meta.get("name").map(String::as_str), Some("tokio"));
    assert_eq!(meta.get("license").map(String::as_str), Some("MIT"));
    assert_eq!(meta.get("kind").map(String::as_str), Some("crate"));
    assert_eq!(meta.get("decision").map(String::as_str), Some("retenu"));
}

#[test]
fn hidden_and_build_folders_are_skipped() {
    let tmp = tempfile::tempdir().unwrap();
    // Crée un .git, un dossier .build avec .cwl piège, et un vrai .cwl.
    write(&tmp.path().join(".git/HEAD"), "ref: refs/heads/main\n");
    write(&tmp.path().join(".build/piege.cwl"), "\\nepasindexer\n");
    write(&tmp.path().join("ok.cwl"), "\\vraimentindexable\n");

    let kb = Kb::open_in_memory().unwrap();
    let r = ingest::ingest_cwl_folder(&kb, tmp.path()).unwrap();
    assert_eq!(r.added, 1, "seul ok.cwl indexé, le .build/ est ignoré");
    assert!(kb.search_fts("nepasindexer", 5).unwrap().is_empty());
    assert_eq!(kb.search_fts("vraimentindexable", 5).unwrap().len(), 1);
}

#[test]
fn front_matter_without_closing_delimiter_is_tolerated() {
    let (pairs, body) = ingest::split_front_matter("---\nname: foo\n");
    // Sans fermeture, on considère tout comme front-matter.
    assert_eq!(pairs, vec![("name", "foo")]);
    assert!(body.is_empty());
}

#[test]
fn text_without_front_matter_is_full_body() {
    let (pairs, body) = ingest::split_front_matter("Sans front-matter.\n");
    assert!(pairs.is_empty());
    assert_eq!(body, "Sans front-matter.\n");
}

#[test]
fn front_matter_strips_quotes_and_ignores_comments() {
    let src = "---\n# commentaire\nname: 'tokio'\nlicense: \"MIT\"\n---\nbody\n";
    let (pairs, body) = ingest::split_front_matter(src);
    let m: std::collections::HashMap<_, _> = pairs.into_iter().collect();
    assert_eq!(m.get("name"), Some(&"tokio"));
    assert_eq!(m.get("license"), Some(&"MIT"));
    assert_eq!(body, "body\n");
}
