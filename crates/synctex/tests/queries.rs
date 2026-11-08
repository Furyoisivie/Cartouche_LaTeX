// SPDX-License-Identifier: GPL-3.0-or-later
//! Concordance sur fixtures (SYN-04) : avant à 2 pt près, inverse à 1 ligne près,
//! seuil de 95 %. Performance (SYN-05) en test ignoré.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;
use synctex::*;

fn dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn load(name: &str) -> (SynctexIndex, Value) {
    let d = dir().join(name);
    let q: Value =
        serde_json::from_str(&fs::read_to_string(d.join("queries.json")).unwrap()).unwrap();
    let file = if d.join("main.synctex.gz").exists() {
        d.join("main.synctex.gz")
    } else {
        d.join("main.synctex")
    };
    let opts = ReadOptions {
        base_dir: q["basePath"].as_str().map(str::to_string),
        case_insensitive: q["caseInsensitive"].as_bool().unwrap_or(false),
    };
    let idx = parse_bytes(&fs::read(file).unwrap(), &opts).unwrap();
    (idx, q)
}

fn abs_path(q: &Value, rel: &str) -> String {
    let ci = q["caseInsensitive"].as_bool().unwrap_or(false);
    normalize_path(q["basePath"].as_str(), rel, ci)
}

fn close(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() <= tol
}

struct Score {
    ok: usize,
    total: usize,
    failures: Vec<String>,
}

fn score_case(name: &str) -> Score {
    let (idx, q) = load(name);
    let ci = q["caseInsensitive"].as_bool().unwrap_or(false);
    let mut s = Score {
        ok: 0,
        total: 0,
        failures: vec![],
    };
    for f in q["forward"].as_array().unwrap() {
        s.total += 1;
        let path = abs_path(&q, f["file"].as_str().unwrap());
        let line = f["line"].as_u64().unwrap() as u32;
        let r = idx.forward(&path, line, ci);
        let exp = f["expectedRects"].as_array().unwrap();
        let first_page_ok = r.rects.first().map(|x| x.page as u64) == f["expectedPage"].as_u64();
        let all_found = exp.iter().all(|e| {
            r.rects.iter().any(|g| {
                g.page as u64 == e["page"].as_u64().unwrap()
                    && close(g.x, e["x"].as_f64().unwrap(), 2.0)
                    && close(g.y, e["y"].as_f64().unwrap(), 2.0)
                    && close(g.width, e["width"].as_f64().unwrap(), 2.0)
                    && close(g.height, e["height"].as_f64().unwrap(), 2.0)
            })
        });
        if first_page_ok && all_found && r.rects.len() == exp.len() {
            s.ok += 1;
        } else if s.failures.len() < 5 {
            s.failures.push(format!(
                "{name} avant {}:{line} -> {:?} attendu {exp:?}",
                f["file"], r.rects
            ));
        }
    }
    for i in q["inverse"].as_array().unwrap() {
        s.total += 1;
        let page = i["page"].as_u64().unwrap() as u32;
        let hit = idx.inverse(page, i["x"].as_f64().unwrap(), i["y"].as_f64().unwrap());
        let exp_path = abs_path(&q, i["expectedFile"].as_str().unwrap());
        let exp_line = i["expectedLine"].as_u64().unwrap() as i64;
        match &hit {
            Some(h) if h.path == exp_path && (h.line as i64 - exp_line).abs() <= 1 => s.ok += 1,
            _ => {
                if s.failures.len() < 10 {
                    s.failures.push(format!(
                        "{name} inverse p{page} ({}, {}) -> {hit:?} attendu {exp_path}:{exp_line}",
                        i["x"], i["y"]
                    ));
                }
            }
        }
    }
    s
}

#[test]
fn concordance_at_least_95_percent() {
    let cases = [
        "simple",
        "multifile",
        "maths",
        "figure",
        "twocolumn",
        "magnification",
        "uncompressed",
    ];
    let mut ok = 0;
    let mut total = 0;
    let mut failures = Vec::new();
    for c in cases {
        let s = score_case(c);
        eprintln!(
            "{c} : {}/{} ({:.1} %)",
            s.ok,
            s.total,
            100.0 * s.ok as f64 / s.total.max(1) as f64
        );
        ok += s.ok;
        total += s.total;
        failures.extend(s.failures);
    }
    let pct = 100.0 * ok as f64 / total as f64;
    eprintln!("concordance globale : {ok}/{total} = {pct:.2} %");
    assert!(
        pct >= 95.0,
        "concordance {pct:.2} % < 95 %\n{}",
        failures.join("\n")
    );
    // Sur des fixtures synthétiques, on attend l'exactitude.
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn preamble_units_and_offsets() {
    let (idx, _) = load("magnification");
    assert_eq!(idx.preamble.unit, 8192.0);
    assert_eq!(idx.preamble.magnification, 1200.0);
    let (idx, q) = load("simple");
    assert_eq!(idx.page_count as u64, q["pages"].as_u64().unwrap());
    // Chemins normalisés : "./" retiré.
    assert_eq!(idx.inputs[0].path, "/home/u/proj/main.tex");
}

#[test]
fn unit_conversion() {
    // 1 pt TeX = 65536 sp = 72/72.27 bp.
    let text = b"SyncTeX Version:1\nInput:1:a.tex\nOutput:pdf\nMagnification:1000\nUnit:1\nX Offset:0\nY Offset:0\nContent:\n{1\n(1,1:65536,655360:6553600,65536,0\n)\n}1\n";
    let idx = parse_text(text, &ReadOptions::default()).unwrap();
    let n = &idx.nodes[0];
    assert!((n.h - 72.0 / 72.27).abs() < 1e-9);
    assert!((n.v - 10.0 * 72.0 / 72.27).abs() < 1e-9);
    assert!((n.width - 100.0 * 72.0 / 72.27).abs() < 1e-9);
}

#[test]
fn near_line_and_empty() {
    let (idx, q) = load("simple");
    let path = abs_path(&q, "main.tex");
    // Ligne 11 : ligne vide du source, sans boîte ; repli sur une voisine (rayon 5).
    let r = idx.forward(&path, 11, false);
    assert!(!r.rects.is_empty());
    assert_ne!(r.used_line, Some(11));
    // Ligne 5000 : aucune boîte à moins de 5 lignes.
    let r = idx.forward(&path, 5000, false);
    assert!(r.rects.is_empty());
    // Fichier inconnu.
    assert!(idx.forward("/ailleurs/x.tex", 12, false).rects.is_empty());
}

#[test]
fn wrapped_paragraph_gives_several_rects() {
    let (idx, q) = load("simple");
    let path = abs_path(&q, "main.tex");
    let multi = q["forward"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["expectedRects"].as_array().unwrap().len() >= 3)
        .unwrap();
    let r = idx.forward(&path, multi["line"].as_u64().unwrap() as u32, false);
    assert!(r.rects.len() >= 3);
    // Triés par page puis y.
    assert!(
        r.rects
            .windows(2)
            .all(|w| (w[0].page, w[0].y) <= (w[1].page, w[1].y))
    );
}

#[test]
fn inverse_outside_text_uses_nearest_baseline() {
    let (idx, q) = load("simple");
    // Dans la marge gauche, à hauteur de la première ligne.
    let first = &q["forward"].as_array().unwrap()[0];
    let r = &first["expectedRects"][0];
    let hit = idx
        .inverse(1, 10.0, r["y"].as_f64().unwrap() + 3.0)
        .unwrap();
    assert_eq!(hit.line as u64, first["line"].as_u64().unwrap());
    assert!(idx.inverse(0, 1.0, 1.0).is_none());
    assert!(idx.inverse(9999, 1.0, 1.0).is_none());
}

#[test]
fn errors() {
    assert_eq!(
        parse_bytes(b"", &ReadOptions::default()).unwrap_err(),
        ReadError::NotSynctex
    );
    assert_eq!(
        parse_bytes(b"hello\nworld\n", &ReadOptions::default()).unwrap_err(),
        ReadError::NotSynctex
    );
    assert!(matches!(
        parse_bytes(&[0x1f, 0x8b, 0, 1, 2], &ReadOptions::default()),
        Err(ReadError::Gzip(_))
    ));
    let bad = b"SyncTeX Version:1\nContent:\n{1\n(zzz\n}1\n";
    assert!(matches!(
        parse_bytes(bad, &ReadOptions::default()),
        Err(ReadError::Format(_, _))
    ));
}

#[test]
fn big_document_loads() {
    let t = Instant::now();
    let (idx, q) = load("big200");
    let load_ms = t.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(idx.page_count, 200);
    let lines = q["lines"].as_u64().unwrap() as u32;
    let path = abs_path(&q, "main.tex");
    let t = Instant::now();
    for i in 0..1000u32 {
        let l = 1 + (i * 37) % lines;
        assert!(!idx.forward(&path, l, false).rects.is_empty());
        let r = idx.forward(&path, l, false).rects[0];
        assert!(
            idx.inverse(r.page, r.x + 5.0, r.y + r.height / 2.0)
                .is_some()
        );
    }
    let q_ms = t.elapsed().as_secs_f64() * 1000.0 / 2000.0;
    eprintln!("200 pages : chargement {load_ms:.1} ms, requête moyenne {q_ms:.3} ms");
}

#[test]
#[ignore = "mesure de performance : cargo test --release -p synctex -- --ignored"]
fn perf_200_pages() {
    let t = Instant::now();
    let (idx, q) = load("big200");
    let load_ms = t.elapsed().as_secs_f64() * 1000.0;
    let lines = q["lines"].as_u64().unwrap() as u32;
    let path = abs_path(&q, "main.tex");
    let mut samples = Vec::new();
    for i in 0..2000u32 {
        let l = 1 + (i * 37) % lines;
        let t = Instant::now();
        let r = idx.forward(&path, l, false).rects[0];
        let _ = idx.inverse(r.page, r.x + 5.0, r.y + 1.0);
        samples.push(t.elapsed().as_secs_f64() * 1000.0 / 2.0);
    }
    samples.sort_by(f64::total_cmp);
    let median = samples[samples.len() / 2];
    eprintln!("chargement {load_ms:.1} ms, médiane {median:.4} ms");
    assert!(load_ms < 150.0);
    assert!(median < 2.0);
}
