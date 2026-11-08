// SPDX-License-Identifier: GPL-3.0-or-later
//! Plan multi-fichiers (PRJ-05).

mod common;

use std::time::Instant;

use common::DirSources;
use texmeta::outline::flatten;
use texmeta::*;

fn compact(nodes: &[OutlineNode], depth: usize, out: &mut Vec<String>) {
    for n in nodes {
        out.push(format!(
            "{}{:?} {} [{}:{}]{}",
            "  ".repeat(depth),
            n.kind,
            n.title,
            n.rel,
            n.line,
            if n.starred { " *" } else { "" }
        ));
        compact(&n.children, depth + 1, out);
    }
}

#[test]
fn outline_tree() {
    let s = DirSources::new("outline");
    let o = build_outline("main.tex", &s);
    let mut lines = Vec::new();
    compact(&o, 0, &mut lines);
    let expected = vec![
        "Preamble Préambule [main.tex:2]",
        "  Documentclass report [main.tex:2]",
        "  Package inputenc [main.tex:3]",
        "  Package amsmath [main.tex:4]",
        "  Package graphicx [main.tex:4]",
        "  LocalSty iker [iker.sty:1]",
        "Part Première partie [main.tex:7]",
        "  Chapter Introduction [main.tex:8]",
        "    Label chap:intro [main.tex:8]",
        "    Todo relire l'introduction [main.tex:9]",
        "    Section Contexte [main.tex:10]",
        "      Label sec:contexte [main.tex:11]",
        "      Figure Une légende très longue qui dépasse largement soixante carac… [main.tex:12]",
        "        Label fig:x [main.tex:15]",
        "      Subsection Détails importants [main.tex:17] *",
        "        Todo vérifier les chiffres [main.tex:18]",
        "        Include chap2.tex [main.tex:19]",
        "  Chapter Méthode [chap2.tex:1]",
        "    Section Mesures [chap2.tex:2]",
        "      Paragraph Note [chap2.tex:3]",
        "      Subsubsection Trop profond [chap2.tex:4]",
        "Appendix Annexes [main.tex:20]",
        "  Chapter Annexe A [main.tex:21]",
        "    Table Résultats [main.tex:22]",
        "      Label tab:res [main.tex:23]",
    ];
    assert_eq!(lines, expected, "\n{}", lines.join("\n"));
    // Identifiants uniques.
    let flat = flatten(&o);
    let mut ids: Vec<&str> = flat.iter().map(|n| n.id.as_str()).collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), flat.len());
}

#[test]
fn outline_uses_overlay_text() {
    let s = MemSources::new().with("main.tex", "\\documentclass{article}\n\\begin{document}\n\\section{Tampon non enregistré}\n\\end{document}\n");
    let o = build_outline("main.tex", &s);
    let flat = flatten(&o);
    assert!(
        flat.iter()
            .any(|n| n.kind == OutlineKind::Section && n.title == "Tampon non enregistré")
    );
}

#[test]
fn outline_10000_lines_fast() {
    let mut text =
        String::from("\\documentclass{report}\n\\usepackage{amsmath}\n\\begin{document}\n");
    for i in 0..2000 {
        text.push_str(&format!("\\section{{Section {i}}}\\label{{sec:{i}}}\nDu texte avec $x^2$ et \\textbf{{gras}}.\n% TODO: point {i}\n\\begin{{figure}}\\caption{{Fig {i}}}\\end{{figure}}\n\n"));
    }
    text.push_str("\\end{document}\n");
    assert!(text.lines().count() >= 10_000);
    let s = MemSources::new().with("main.tex", &text);
    let t = Instant::now();
    let o = build_outline("main.tex", &s);
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(
        flatten(&o)
            .iter()
            .filter(|n| n.kind == OutlineKind::Section)
            .count(),
        2000
    );
    // Budget de 50 ms en release ; marge large en debug.
    let budget = if cfg!(debug_assertions) { 1000.0 } else { 50.0 };
    assert!(ms < budget, "plan de 10 000 lignes en {ms:.1} ms");
}
