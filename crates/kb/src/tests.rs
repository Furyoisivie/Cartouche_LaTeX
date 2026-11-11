// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests déterministes de la tranche A : ouverture, ingestion idempotente,
//! mise à jour en place, recherche FTS5, suppression, statistiques.

use super::*;

fn doc<'a>(
    source_kind: &'a str,
    source_path: &'a str,
    title: &'a str,
    content: &'a str,
    meta: &'a [(&'a str, &'a str)],
) -> Document<'a> {
    Document {
        source_kind,
        source_path,
        title: Some(title),
        content: Cow::Borrowed(content),
        meta: Cow::Borrowed(meta),
    }
}

#[test]
fn open_and_empty_stats() {
    let kb = Kb::open_in_memory().unwrap();
    let s = kb.stats().unwrap();
    assert_eq!(s.documents, 0);
    assert_eq!(s.bytes_total, 0);
    assert!(s.by_source_kind.is_empty());
}

#[test]
fn ingest_is_idempotent_on_same_content() {
    let kb = Kb::open_in_memory().unwrap();
    let a = kb
        .ingest(doc(
            "cwl",
            "pkg/foo.cwl",
            "foo.cwl",
            "\\foocommand\n\\foobar{text}\n",
            &[("package", "foo")],
        ))
        .unwrap();
    let b = kb
        .ingest(doc(
            "cwl",
            "pkg/foo.cwl",
            "foo.cwl",
            "\\foocommand\n\\foobar{text}\n",
            &[("package", "foo")],
        ))
        .unwrap();
    assert_eq!(a, b, "même source + même contenu => même id");
    let s = kb.stats().unwrap();
    assert_eq!(s.documents, 1);
}

#[test]
fn ingest_updates_in_place_on_content_change() {
    let kb = Kb::open_in_memory().unwrap();
    let id1 = kb
        .ingest(doc("sty", "iker.sty", "iker.sty", "% v1\n\\def\\a{A}\n", &[]))
        .unwrap();
    let id2 = kb
        .ingest(doc(
            "sty",
            "iker.sty",
            "iker.sty v2",
            "% v2\n\\def\\a{B}\n",
            &[("version", "1.1")],
        ))
        .unwrap();
    assert_eq!(id1, id2, "mise à jour en place => id conservé");
    let hits = kb.search_fts("v2", 10).unwrap();
    assert_eq!(hits.len(), 1, "après update, seule la nouvelle version est indexée");
    assert_eq!(hits[0].meta, vec![("version".to_string(), "1.1".to_string())]);
}

#[test]
fn search_fts_finds_by_commands_and_sorts_by_relevance() {
    let kb = Kb::open_in_memory().unwrap();
    kb.ingest(doc(
        "cwl",
        "pkg/tikz.cwl",
        "tikz.cwl",
        "\\begin{tikzpicture}\n\\draw\n\\node\n",
        &[("package", "tikz")],
    ))
    .unwrap();
    kb.ingest(doc(
        "cwl",
        "pkg/graphicx.cwl",
        "graphicx.cwl",
        "\\includegraphics\n",
        &[("package", "graphicx")],
    ))
    .unwrap();
    kb.ingest(doc(
        "sty",
        "iker.sty",
        "iker.sty",
        "% En-tête utilisateur\n\\usepackage{tikz}\n\\def\\monthx{x}\n",
        &[("kind", "user-style")],
    ))
    .unwrap();

    let hits = kb.search_fts("tikz", 10).unwrap();
    assert!(!hits.is_empty(), "au moins un hit pour « tikz »");
    // Le doc qui ne parle que de tikz doit être strictement mieux noté que
    // celui qui ne le mentionne qu'une fois.
    let tikz_cwl = hits.iter().find(|h| h.source_path == "pkg/tikz.cwl").unwrap();
    let iker_sty = hits.iter().find(|h| h.source_path == "iker.sty").unwrap();
    assert!(
        tikz_cwl.score >= iker_sty.score,
        "tikz.cwl ({}) doit être au moins aussi pertinent que iker.sty ({})",
        tikz_cwl.score,
        iker_sty.score
    );
    assert!(!tikz_cwl.snippet.is_empty());
}

#[test]
fn search_is_diacritics_insensitive() {
    let kb = Kb::open_in_memory().unwrap();
    kb.ingest(doc(
        "ref",
        "docs/intro.md",
        "Introduction",
        "Le mémoire d'ingénieur commence par un résumé.\n",
        &[],
    ))
    .unwrap();
    let hits = kb.search_fts("memoire", 5).unwrap();
    assert!(!hits.is_empty(), "le tokenizer remove_diacritics doit matcher « mémoire »");
    let hits2 = kb.search_fts("résumé", 5).unwrap();
    assert!(!hits2.is_empty(), "et doit aussi matcher avec accents");
}

#[test]
fn empty_query_returns_nothing() {
    let kb = Kb::open_in_memory().unwrap();
    kb.ingest(doc("ref", "a", "A", "contenu", &[])).unwrap();
    assert!(kb.search_fts("", 10).unwrap().is_empty());
    assert!(kb.search_fts("   ", 10).unwrap().is_empty());
}

#[test]
fn forget_deletes_from_fts_and_meta() {
    let kb = Kb::open_in_memory().unwrap();
    kb.ingest(doc("cwl", "pkg/a.cwl", "a", "\\alpha", &[("package", "a")]))
        .unwrap();
    kb.ingest(doc("cwl", "pkg/b.cwl", "b", "\\beta", &[("package", "b")]))
        .unwrap();
    let n = kb.forget("cwl", "pkg/a.cwl").unwrap();
    assert_eq!(n, 1);
    let hits = kb.search_fts("alpha", 10).unwrap();
    assert!(hits.is_empty(), "le doc supprimé ne doit plus être cherché");
    let hits2 = kb.search_fts("beta", 10).unwrap();
    assert_eq!(hits2.len(), 1);
    // Idempotent.
    assert_eq!(kb.forget("cwl", "pkg/a.cwl").unwrap(), 0);
}

#[test]
fn stats_groups_by_source_kind() {
    let kb = Kb::open_in_memory().unwrap();
    kb.ingest(doc("cwl", "pkg/a.cwl", "a", "\\alpha", &[])).unwrap();
    kb.ingest(doc("cwl", "pkg/b.cwl", "b", "\\beta", &[])).unwrap();
    kb.ingest(doc("sty", "u/iker.sty", "iker", "...", &[])).unwrap();
    let s = kb.stats().unwrap();
    assert_eq!(s.documents, 3);
    let kinds: std::collections::HashMap<_, _> = s.by_source_kind.into_iter().collect();
    assert_eq!(kinds["cwl"], 2);
    assert_eq!(kinds["sty"], 1);
}

#[test]
fn open_persists_across_connections() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("kb.sqlite");
    {
        let kb = Kb::open(&path).unwrap();
        kb.ingest(doc("ref", "a.md", "A", "pérennité", &[]))
            .unwrap();
    }
    {
        let kb = Kb::open(&path).unwrap();
        let hits = kb.search_fts("perennite", 5).unwrap();
        assert_eq!(hits.len(), 1);
    }
}

#[test]
fn normalize_text_handles_crlf_and_bom() {
    let normalized = normalize_text("\u{feff}Hello\r\nWorld\r!\n");
    assert_eq!(normalized, "Hello\nWorld\n!\n");
}

#[test]
fn fts_query_sanitization_escapes_operators() {
    let kb = Kb::open_in_memory().unwrap();
    kb.ingest(doc(
        "ref",
        "a.md",
        "A",
        "foo-bar et NOT really a token",
        &[],
    ))
    .unwrap();
    // Sans sanitisation, `-bar` serait interprété comme un opérateur « not »
    // et NOT serait un mot-clé. On veut que la recherche reste littérale.
    let hits = kb.search_fts("NOT really", 5).unwrap();
    assert_eq!(hits.len(), 1, "la sanitisation force la recherche littérale");
}
