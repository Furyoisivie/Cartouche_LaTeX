// SPDX-License-Identifier: GPL-3.0-or-later
//! Compilation réelle (7.3) : ignorée sans TeX, exécutée en CI Windows avec
//! TeX Live (`cargo test --workspace -- --include-ignored`).

mod common;

use std::time::Duration;

use cartouche_lib::ipc::types::*;
use common::*;

/// Les tests de ce fichier lancent de vrais moteurs : exécution en série.
static SERIAL: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

async fn detect(e: &Env) -> bool {
    let r = e.core.env_detect(true).await;
    matches!(
        r.tex.kind,
        TexDistributionKind::Texlive | TexDistributionKind::Miktex
    )
}

async fn compile(e: &Env, project: &str, root: Option<&str>) -> CompileResult {
    let dir = e.project_dir(project);
    let target = match root {
        Some(r) => dir.join(r),
        None => dir.clone(),
    };
    e.core.open_project(&target.to_string_lossy()).unwrap();
    e.rec.clear();
    e.core
        .compile
        .start(&CompileStartReq {
            kind: CompileKind::Build,
            trigger: CompileTrigger::Manual,
            recipe: None,
            root_rel: None,
        })
        .unwrap();
    assert!(
        wait_for(|| !finished(&e.rec).is_empty(), 120_000).await,
        "compilation trop longue"
    );
    finished(&e.rec).remove(0)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "nécessite une distribution TeX (CI Windows)"]
async fn real_projects() {
    let _g = SERIAL.lock().await;
    for (proj, root, expect_ok) in [
        ("simple", None, true),
        ("multifile", None, true),
        ("subfiles", None, true),
        ("spaces dir", None, true),
        ("error-undefined", None, false),
    ] {
        let e = env_with(proj);
        if !detect(&e).await {
            eprintln!("pas de TeX : test ignoré");
            return;
        }
        let r = compile(&e, proj, root).await;
        if expect_ok {
            assert_eq!(
                r.status,
                CompileStatusKind::Success,
                "{proj} : {:?} {:?}",
                r.message,
                r.diagnostics
            );
        } else {
            assert_eq!(r.status, CompileStatusKind::Failure);
            let d = r
                .diagnostics
                .iter()
                .find(|d| d.code == DiagnosticCode::UndefinedControlSequence)
                .unwrap();
            assert_eq!(
                (d.file.as_ref().unwrap().rel.as_deref(), d.line),
                (Some("main.tex"), Some(4))
            );
        }
        assert!(
            r.pdf.is_some() && r.synctex,
            "{proj} : PDF et SyncTeX attendus"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "nécessite une distribution TeX (CI Windows)"]
async fn cancel_leaves_no_process() {
    let _g = SERIAL.lock().await;
    let e = env_with("simple");
    if !detect(&e).await {
        return;
    }
    let dir = e.project_dir("simple");
    // Document volontairement long.
    let mut body = String::from("\\documentclass{article}\\begin{document}\n");
    for i in 0..20000 {
        body.push_str(&format!("Paragraphe {i}. \\par\n"));
    }
    body.push_str("\\end{document}\n");
    std::fs::write(dir.join("main.tex"), body).unwrap();
    e.core.open_project(&dir.to_string_lossy()).unwrap();
    e.core
        .compile
        .start(&CompileStartReq {
            kind: CompileKind::Build,
            trigger: CompileTrigger::Manual,
            recipe: None,
            root_rel: None,
        })
        .unwrap();
    tokio::time::sleep(Duration::from_millis(800)).await;
    let t = std::time::Instant::now();
    assert!(e.core.compile.cancel());
    assert!(wait_for(|| !finished(&e.rec).is_empty(), 5000).await);
    assert!(
        t.elapsed() < Duration::from_millis(500),
        "CMP-07 : {:?}",
        t.elapsed()
    );
    assert_eq!(finished(&e.rec)[0].status, CompileStatusKind::Cancelled);
    // Aucun moteur vivant (les zombies déjà tués sont ignorés), y compris les petits-enfants rattachés à init.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let mut s = sysinfo::System::new();
    s.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    let alive: Vec<String> = s
        .processes()
        .values()
        .filter(|p| p.status() != sysinfo::ProcessStatus::Zombie)
        .filter(|p| p.cwd().is_some_and(|c| c.starts_with(&dir)))
        .map(|p| p.name().to_string_lossy().to_lowercase())
        .filter(|n| {
            n.contains("pdflatex")
                || n.contains("perl")
                || n.contains("latexmk")
                || n.contains("pdftex")
        })
        .collect();
    assert!(alive.is_empty(), "processus restants : {alive:?}");
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "nécessite XeLaTeX (CI Windows)"]
async fn magic_xelatex() {
    let _g = SERIAL.lock().await;
    let e = env_with("magic-xelatex");
    if !detect(&e).await {
        return;
    }
    let r = compile(&e, "magic-xelatex", None).await;
    assert!(matches!(r.recipe, RecipeId::LatexmkXe | RecipeId::DirectXe));
    assert_eq!(r.status, CompileStatusKind::Success, "{:?}", r.diagnostics);
}
