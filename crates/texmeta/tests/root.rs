// SPDX-License-Identifier: GPL-3.0-or-later
//! Détection de la racine : une fixture par règle UX 6.2 (PRJ-02), inclusions (PRJ-04), PRJ-09.

mod common;

use common::DirSources;
use texmeta::*;

fn detect(
    project: &str,
    active: Option<&str>,
    explicit: Option<&str>,
    folder: &str,
) -> RootDetection {
    let s = DirSources::new(project);
    detect_root(
        &RootQuery {
            explicit,
            active,
            folder_name: folder,
        },
        &s,
    )
}

#[test]
fn rule1_explicit() {
    let d = detect(
        "includes",
        Some("chapitres/intro.tex"),
        Some("autre.tex"),
        "includes",
    );
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("autre.tex"), RootReason::Explicit)
    );
}

#[test]
fn rule2_magic_comment() {
    let d = detect("magic", Some("parts/orphelin.tex"), None, "magic");
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("rapport.tex"), RootReason::MagicComment)
    );
}

#[test]
fn rule3_includes_active_transitively() {
    let d = detect("includes", Some("chapitres/detail.tex"), None, "includes");
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("rapport.tex"), RootReason::IncludesActive)
    );
}

#[test]
fn rule4_subfiles() {
    // ch1 est inclus par these.tex : la règle 3 s'applique d'abord.
    let d = detect("subfiles", Some("chap/ch1.tex"), None, "subfiles");
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("these.tex"), RootReason::IncludesActive)
    );
    // brouillon n'est inclus par personne : règle 4 (option sans extension).
    let d = detect("subfiles", Some("chap/brouillon.tex"), None, "subfiles");
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("these.tex"), RootReason::Subfiles)
    );
    // Les sous-fichiers ne sont jamais candidats.
    assert_eq!(d.candidates, vec!["these.tex".to_string()]);
}

#[test]
fn rule5_active_has_documentclass() {
    let d = detect("activedc", Some("b.tex"), None, "activedc");
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("b.tex"), RootReason::ActiveHasDocumentclass)
    );
}

#[test]
fn rule6_name_heuristic() {
    let d = detect("names", Some("notes.tex"), None, "names");
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("main.tex"), RootReason::NameHeuristic)
    );
    let d = detect("folder/MonProjet", None, None, "MonProjet");
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("MonProjet.tex"), RootReason::NameHeuristic)
    );
}

#[test]
fn single_ambiguous_none() {
    let d = detect("single", Some("part.tex"), None, "single");
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("doc.tex"), RootReason::IncludesActive)
    );
    let d = detect("single", None, None, "single");
    assert_eq!(
        (d.root.as_deref(), d.reason),
        (Some("doc.tex"), RootReason::SingleCandidate)
    );
    let d = detect("ambiguous", Some("commun.tex"), None, "ambiguous");
    assert_eq!((d.root.as_deref(), d.reason), (None, RootReason::Ambiguous));
    assert_eq!(d.candidates, vec!["x.tex".to_string(), "y.tex".to_string()]);
    let d = detect("none", Some("fragment.tex"), None, "none");
    assert_eq!((d.root.as_deref(), d.reason), (None, RootReason::None));
}

#[test]
fn include_graph_all_forms() {
    let s = DirSources::new("inclusions");
    let g = build_graph("main.tex", &s);
    assert_eq!(
        g.files,
        vec![
            "main.tex",
            "macros.tex",
            "a.tex",
            "b.tex",
            "chapitre 1.tex",
            "annexes/annexe.tex",
            "annexes/sous/s.tex",
            "annexes/local.tex",
            "Mémoire 2026/résumé.tex",
            "boucle.tex",
            "boucle2.tex",
        ]
    );
    assert!(g.has_cycle, "le cycle boucle/boucle2 doit être détecté");
    assert_eq!(g.bib_files, vec!["refs.bib", "biblio/autres.bib"]);
    assert_eq!(g.missing, vec!["absent".to_string()]);
    // Les inclusions commentées sont ignorées.
    assert!(!g.files.iter().any(|f| f.contains("commente")));
}

#[test]
fn prj09_tab_change_policy() {
    let s = DirSources::new("includes");
    // Racine fixée explicitement : jamais de recalcul.
    assert!(!should_redetect_on_active_change(
        true,
        false,
        Some("rapport.tex"),
        Some("autre.tex"),
        &s
    ));
    // Fichier du graphe courant : pas de recalcul.
    assert!(!should_redetect_on_active_change(
        false,
        false,
        Some("rapport.tex"),
        Some("chapitres/detail.tex"),
        &s
    ));
    // Fichier d'un autre document : recalcul.
    assert!(should_redetect_on_active_change(
        false,
        false,
        Some("rapport.tex"),
        Some("autre.tex"),
        &s
    ));
    // Réglage "racine suit le fichier actif".
    assert!(should_redetect_on_active_change(
        false,
        true,
        Some("rapport.tex"),
        Some("chapitres/intro.tex"),
        &s
    ));
    // Fichier non .tex : jamais.
    assert!(!should_redetect_on_active_change(
        false,
        false,
        Some("rapport.tex"),
        Some("refs.bib"),
        &s
    ));
}
