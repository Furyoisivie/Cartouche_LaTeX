// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests sur fixtures (section 7.1) : chaque `<cas>.expected.json` décrit les
//! entrées attendues, dans l'ordre, et quelques champs globaux.
//!
//! Les fixtures sont générées par `gen_fixtures.py` à partir de journaux
//! représentatifs de TeX Live 2026 et MiKTeX 25 ; elles doivent être complétées
//! par de vrais journaux produits sous Windows (règle R5 : tout bogue ajoute une fixture).

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::Value;
use texlog::*;

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

fn kind_of(s: &str) -> LogKind {
    match s {
        "tex" => LogKind::Tex,
        "latexmkOutput" => LogKind::LatexmkOutput,
        "bibtexBlg" => LogKind::BibtexBlg,
        "biberBlg" => LogKind::BiberBlg,
        "makeindexIlg" => LogKind::MakeindexIlg,
        "tectonicOutput" => LogKind::TectonicOutput,
        other => panic!("type inconnu {other}"),
    }
}

struct Case {
    name: String,
    text: String,
    expected: Value,
}

fn load_cases() -> Vec<Case> {
    let mut out = Vec::new();
    for entry in fs::read_dir(fixtures_dir()).unwrap() {
        let p = entry.unwrap().path();
        let fname = p.file_name().unwrap().to_string_lossy().to_string();
        let Some(stem) = fname.strip_suffix(".expected.json") else {
            continue;
        };
        let expected: Value = serde_json::from_str(&fs::read_to_string(&p).unwrap()).unwrap();
        let input = ["log", "blg", "ilg", "txt"]
            .iter()
            .map(|e| fixtures_dir().join(format!("{stem}.{e}")))
            .find(|p| p.exists())
            .unwrap_or_else(|| panic!("entrée manquante pour {stem}"));
        let bytes = fs::read(input).unwrap();
        out.push(Case {
            name: stem.to_string(),
            text: String::from_utf8_lossy(&bytes).into_owned(),
            expected,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

fn ctx_of(expected: &Value) -> LogContext {
    LogContext {
        kind: kind_of(expected["kind"].as_str().unwrap()),
        max_print_line: expected["maxPrintLine"].as_u64().map(|v| v as usize),
    }
}

fn ser<T: serde::Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap()
}

fn check_case(c: &Case) -> Result<(), String> {
    let parsed = parse_log(&c.text, &ctx_of(&c.expected));
    let exp_entries = c.expected["entries"].as_array().unwrap();
    if parsed.entries.len() != exp_entries.len() {
        return Err(format!(
            "{} : {} entrées obtenues, {} attendues\n{:#?}",
            c.name,
            parsed.entries.len(),
            exp_entries.len(),
            parsed
                .entries
                .iter()
                .map(|e| (
                    e.severity,
                    e.code,
                    e.file.clone(),
                    e.line,
                    e.message.clone()
                ))
                .collect::<Vec<_>>()
        ));
    }
    for (i, (got, exp)) in parsed.entries.iter().zip(exp_entries).enumerate() {
        let g = ser(got);
        for key in ["severity", "code", "file", "line"] {
            if g[key] != exp[key] {
                return Err(format!(
                    "{} entrée {i} : {key} = {} attendu {}\n{got:#?}",
                    c.name, g[key], exp[key]
                ));
            }
        }
        for key in ["command", "package", "endLine", "source"] {
            if let Some(v) = exp.get(key)
                && &g[key] != v
            {
                return Err(format!(
                    "{} entrée {i} : {key} = {} attendu {v}",
                    c.name, g[key]
                ));
            }
        }
        if let Some(sub) = exp.get("messageContains").and_then(|v| v.as_str())
            && !got.message.contains(sub)
        {
            return Err(format!(
                "{} entrée {i} : message {:?} sans {sub:?}",
                c.name, got.message
            ));
        }
        if let Some(sub) = exp.get("detailContains").and_then(|v| v.as_str())
            && !got.detail.as_deref().unwrap_or("").contains(sub)
        {
            return Err(format!(
                "{} entrée {i} : détail {:?} sans {sub:?}",
                c.name, got.detail
            ));
        }
        if got.raw.is_empty() || got.log_line == 0 {
            return Err(format!("{} entrée {i} : raw ou logLine vide", c.name));
        }
    }
    let p = ser(&parsed);
    for key in [
        "outputFile",
        "pages",
        "rerunNeeded",
        "fatal",
        "missingFiles",
    ] {
        if let Some(v) = c.expected.get(key)
            && &p[key] != v
        {
            return Err(format!("{} : {key} = {} attendu {v}", c.name, p[key]));
        }
    }
    if let Some(list) = c.expected.get("miktexInstalls").and_then(|v| v.as_array()) {
        let got: Vec<String> = c
            .text
            .lines()
            .filter_map(miktex_installing_package)
            .collect();
        let exp: Vec<String> = list
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        if got != exp {
            return Err(format!(
                "{} : installations MiKTeX {got:?} attendu {exp:?}",
                c.name
            ));
        }
    }
    Ok(())
}

#[test]
fn fixtures_match_expected() {
    let cases = load_cases();
    assert!(
        cases.len() >= 30,
        "au moins 30 fixtures attendues, {} trouvées",
        cases.len()
    );
    let failures: Vec<String> = cases.iter().filter_map(|c| check_case(c).err()).collect();
    if !failures.is_empty() {
        panic!(
            "{} cas en échec :\n\n{}",
            failures.len(),
            failures.join("\n\n")
        );
    }
}

/// Générateur pseudo-aléatoire déterministe (xorshift64*).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() % n as u64) as usize
        }
    }
}

#[test]
fn fuzz_never_panics() {
    let cases = load_cases();
    let mut rng = Rng(0x00C0_FFEE_1234_5678);
    let noise: &[&str] = &[
        "(",
        ")",
        "! ",
        "l.",
        "\n",
        ":",
        "./a.tex:",
        "(./",
        "\"",
        "Package x Warning: ",
        "(x)  ",
        "Overfull \\hbox (",
        "é",
        "\r\n",
        "{",
        "}",
        "\\",
    ];
    let kinds = [
        LogKind::Tex,
        LogKind::LatexmkOutput,
        LogKind::BibtexBlg,
        LogKind::BiberBlg,
        LogKind::MakeindexIlg,
        LogKind::TectonicOutput,
    ];
    for iter in 0..10_000 {
        let base = &cases[rng.below(cases.len())].text;
        let mut s: Vec<char> = base.chars().collect();
        // Troncature.
        if rng.below(3) == 0 {
            let cut = rng.below(s.len() + 1);
            s.truncate(cut);
        }
        // Mutations.
        for _ in 0..rng.below(8) {
            if s.is_empty() {
                break;
            }
            let pos = rng.below(s.len());
            match rng.below(3) {
                0 => {
                    s.remove(pos);
                }
                1 => {
                    let n = noise[rng.below(noise.len())];
                    for (k, ch) in n.chars().enumerate() {
                        s.insert(pos + k, ch);
                    }
                }
                _ => {
                    let len = rng.below(40).min(s.len() - pos);
                    s.drain(pos..pos + len);
                }
            }
        }
        let text: String = s.into_iter().collect();
        let ctx = LogContext {
            kind: kinds[iter % kinds.len()],
            max_print_line: if iter % 2 == 0 { Some(1000) } else { None },
        };
        // `parse_log` capture les paniques ; on vérifie ici l'absence de panique dans le code interne.
        let r = std::panic::catch_unwind(|| texlog::rules::parse_tex(&text, &ctx));
        assert!(r.is_ok(), "panique sur l'itération {iter}");
        let _ = parse_log(&text, &ctx);
    }
}

fn big_log() -> String {
    let cases = load_cases();
    let mut s = String::new();
    while s.len() < 5 * 1024 * 1024 {
        for c in cases.iter().filter(|c| c.expected["kind"] == "tex") {
            s.push_str(&c.text);
            s.push('\n');
        }
    }
    s
}

#[test]
fn big_log_parses() {
    // Vérifie le passage à l'échelle en debug ; la borne de 100 ms est testée en release.
    let s = big_log();
    let p = parse_log(&s, &LogContext::tex());
    assert!(!p.entries.is_empty());
}

#[test]
#[ignore = "mesure de performance : cargo test --release -p texlog -- --ignored"]
fn perf_5mib_under_100ms() {
    let s = big_log();
    let t = Instant::now();
    let p = parse_log(&s, &LogContext::tex());
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    eprintln!("5 Mio : {ms:.1} ms, {} entrées", p.entries.len());
    // Budget LOG-06 en release ; marge en debug (`--include-ignored` sans `--release`).
    let budget = if cfg!(debug_assertions) {
        2000.0
    } else {
        100.0
    };
    assert!(ms < budget, "parsing de 5 Mio en {ms:.1} ms");
}
