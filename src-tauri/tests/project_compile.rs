// SPDX-License-Identifier: GPL-3.0-or-later
//! Projet + compilation de bout en bout sans webview (Unix : fausse
//! distribution TeX en scripts shell ; processus, watcher, journaux et
//! SyncTeX réels).

mod common;

use std::time::Duration;

use cartouche_lib::ipc::error::ErrorCode;
use cartouche_lib::ipc::events;
use cartouche_lib::ipc::types::*;
use common::*;

fn build(trigger: CompileTrigger) -> CompileStartReq {
    CompileStartReq {
        kind: CompileKind::Build,
        trigger,
        recipe: None,
        root_rel: None,
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn open_detects_root_outline_and_recents() {
    let e = env_with("multifile");
    let dir = e.project_dir("multifile");
    let t = std::time::Instant::now();
    let info = e.core.open_project(&dir.to_string_lossy()).unwrap();
    assert!(
        t.elapsed() < Duration::from_millis(300),
        "PRJ-01 : {:?}",
        t.elapsed()
    );
    assert_eq!(info.root.root_rel.as_deref(), Some("main.tex"));
    assert_eq!(info.root.reason, RootReason::SingleCandidate);
    assert_eq!(
        info.root.includes,
        vec!["chapitres/intro.tex", "chapitres/methode.tex"]
    );
    assert_eq!(info.trust, TrustState::Trusted);
    assert_eq!(info.out_dir, ".build");
    // Plan émis après 300 ms.
    assert!(wait_for(|| !e.rec.of(events::PROJECT_OUTLINE).is_empty(), 2000).await);
    let o: Outline = serde_json::from_value(e.rec.of(events::PROJECT_OUTLINE)[0].clone()).unwrap();
    let flat = texmeta::outline::flatten(&o.nodes);
    assert!(flat.iter().any(|n| n.kind == OutlineKind::Chapter
        && n.title == "Méthode"
        && n.rel == "chapitres/methode.tex"));
    assert!(
        flat.iter()
            .any(|n| n.kind == OutlineKind::Label && n.title == "chap:intro")
    );
    // Fichier actif inclus : racine inchangée (PRJ-09).
    let r = e
        .core
        .set_active(Some("chapitres/intro.tex".into()))
        .unwrap();
    assert_eq!(r.root_rel.as_deref(), Some("main.tex"));
    // Tampon non enregistré utilisé par le plan.
    e.core
        .editor_report(EditorStateReport {
            active_rel: Some("chapitres/intro.tex".into()),
            buffers: vec![BufferReport {
                rel: "chapitres/intro.tex".into(),
                version: 2,
                dirty: true,
                text: Some("\\chapter{Intro modifiée}\n".into()),
            }],
            selection: None,
        })
        .unwrap();
    assert!(
        wait_for(
            || e.rec
                .of(events::PROJECT_OUTLINE)
                .iter()
                .any(|v| v.to_string().contains("Intro modifiée")),
            2000
        )
        .await
    );
    // Racine explicite mémorisée dans les récents.
    let r = e
        .core
        .set_root(Some("chapitres/methode.tex".into()))
        .unwrap();
    assert_eq!(
        (r.root_rel.as_deref(), r.reason),
        (Some("chapitres/methode.tex"), RootReason::Explicit)
    );
    assert_eq!(
        e.core.set_root(Some("refs.bib".into())).unwrap_err().code,
        ErrorCode::InvalidArgument
    );
    e.core.close_project();
    let info = e.core.open_project(&dir.to_string_lossy()).unwrap();
    assert_eq!(info.root.reason, RootReason::Explicit);
    assert_eq!(e.core.recents.lock().list()[0].name, "multifile");
    e.core.set_root(None).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn single_file_and_trust() {
    let e = env_with("subfiles");
    let dir = e.project_dir("subfiles");
    let info = e
        .core
        .open_project(&dir.join("chap/ch1.tex").to_string_lossy())
        .unwrap();
    assert!(info.single_file);
    assert_eq!(info.root.root_rel.as_deref(), Some("ch1.tex"));
    assert_eq!(info.root.reason, RootReason::Explicit);
    // latexmkrc : confiance demandée.
    std::fs::write(dir.join("latexmkrc"), "$pdf_mode = 1;\n").unwrap();
    let info = e.core.open_project(&dir.to_string_lossy()).unwrap();
    assert_eq!(info.trust, TrustState::Unknown);
    assert_eq!(info.trust_reasons, vec![TrustReason::Latexmkrc]);
    let info = e.core.set_trust(false).unwrap();
    assert_eq!(info.trust, TrustState::Restricted);
    // Mémorisé.
    let info = e.core.open_project(&dir.to_string_lossy()).unwrap();
    assert_eq!(info.trust, TrustState::Restricted);
    let spec = e
        .core
        .job_spec(
            CompileKind::Clean,
            CompileTrigger::Manual,
            Some(RecipeId::LatexmkPdf),
            None,
            "j",
        )
        .unwrap();
    assert!(!spec.trusted);
    let args = cartouche_lib::compile::recipes::main_command(&spec.params()).args_str();
    assert!(args.contains(&"-norc".to_string()) && args.contains(&"-no-shell-escape".to_string()));
}

#[tokio::test(flavor = "multi_thread")]
async fn no_tex_is_unavailable() {
    let e = env_with("simple");
    e.core
        .open_project(&e.project_dir("simple").to_string_lossy())
        .unwrap();
    set_tex(&e.core, TexDistribution::none());
    let err = e
        .core
        .compile
        .start(&build(CompileTrigger::Manual))
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Unavailable);
    assert!(err.message.starts_with("Aucune distribution TeX trouvée."));
}

#[cfg(unix)]
mod unix {
    use super::*;

    const ERR_LOG: &str = "This is pdfTeX, Version 3.141592653-2.6-1.40.28 (TeX Live 2026)\n file:line:error style messages enabled.\n(./main.tex\n./main.tex:4: Undefined control sequence.\nl.4 \\undefinedcommand\n                     \n)\nOutput written on .build/main.pdf (1 page, 1234 bytes).\n";

    #[tokio::test(flavor = "multi_thread")]
    async fn compile_failure_diagnostics_pdf_synctex() {
        let e = env_with("error-undefined");
        let dir = e.project_dir("error-undefined");
        e.core.open_project(&dir.to_string_lossy()).unwrap();
        set_tex(&e.core, fake_texlive(&e.tmp.path().join("tex"), ERR_LOG, 1));
        // latexmk disponible (Perl utilisable) : recette par défaut.
        let ack = e
            .core
            .compile
            .start(&build(CompileTrigger::Manual))
            .unwrap();
        assert_eq!(ack.state, CompileAckState::Started);
        assert!(wait_for(|| !finished(&e.rec).is_empty(), 10_000).await);
        let r = &finished(&e.rec)[0];
        assert_eq!(r.recipe, RecipeId::LatexmkPdf);
        assert_eq!(r.status, CompileStatusKind::Failure);
        assert_eq!(r.counts.errors, 1);
        let d = &r.diagnostics[0];
        assert_eq!(
            (
                d.file.as_ref().unwrap().rel.as_deref(),
                d.line,
                d.command.as_deref()
            ),
            (Some("main.tex"), Some(4), Some("\\undefinedcommand"))
        );
        let pdf = r.pdf.as_ref().expect("PDF servi malgré l'échec non fatal");
        assert!(pdf.url.contains(&pdf.build_id));
        assert!(r.synctex);
        // Événements de démarrage, de sortie (moteur reçoit max_print_line=1000, CMP-02).
        let started = e.rec.of(events::COMPILE_STARTED);
        assert!(
            started[0]["commandLine"]
                .as_str()
                .unwrap()
                .contains("-synctex=1")
        );
        let out: String = e
            .rec
            .of(events::COMPILE_OUTPUT)
            .iter()
            .map(|v| v["chunk"].as_str().unwrap().to_string())
            .collect();
        assert!(out.contains("max_print_line=1000"), "{out}");
        // PDF copié à côté de la racine (CMP-13) et servi par le protocole.
        assert!(dir.join("main.pdf").is_file());
        let resp = cartouche_lib::compile::pdf_cache::handle(
            &e.core.pdf,
            "GET",
            &format!("/pdf/{}", pdf.build_id),
            Some("bytes=0-3"),
        );
        assert_eq!((resp.status, resp.body.as_ref()), (206, &b"%PDF"[..]));
        // SyncTeX natif : avant puis inverse avec le buildId courant (SYN-11).
        assert!(
            wait_for(
                || e.core.synctex.status(false).build_id.as_deref() == Some(pdf.build_id.as_str()),
                3000
            )
            .await
        );
        let f = cartouche_lib::ipc::commands::synctex::forward(
            &e.core,
            SyncForwardReq {
                rel: "main.tex".into(),
                line: 4,
                column: None,
            },
        )
        .await
        .unwrap();
        assert_eq!(f.build_id, pdf.build_id);
        assert_eq!(f.rects.len(), 1);
        let rr = f.rects[0];
        let inv = cartouche_lib::ipc::commands::synctex::inverse(
            &e.core,
            SyncInverseReq {
                build_id: pdf.build_id.clone(),
                page: 1,
                x: rr.x + 20.0,
                y: rr.y + rr.height / 2.0,
                word_hint: None,
            },
        )
        .await
        .unwrap()
        .unwrap();
        assert_eq!((inv.file.rel.as_deref(), inv.line), (Some("main.tex"), 4));
        assert_eq!(
            cartouche_lib::ipc::commands::synctex::inverse(
                &e.core,
                SyncInverseReq {
                    build_id: "ancien".into(),
                    page: 1,
                    x: 1.0,
                    y: 1.0,
                    word_hint: None
                }
            )
            .await
            .unwrap_err()
            .code,
            ErrorCode::Stale
        );
        // Journal brut.
        assert!(
            e.core
                .compile
                .log_text(None)
                .unwrap()
                .text
                .contains("Undefined control sequence")
        );
        // pdf_open_existing après réouverture.
        e.core.close_project();
        e.core.open_project(&dir.to_string_lossy()).unwrap();
        let existing = e.core.open_existing_pdf(None).unwrap().unwrap();
        assert!(!existing.stale);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn direct_recipe_without_perl_and_success() {
        let e = env_with("simple");
        let dir = e.project_dir("simple");
        e.core.open_project(&dir.to_string_lossy()).unwrap();
        let mut tex = fake_texlive(
            &e.tmp.path().join("tex"),
            "(./main.tex)\nOutput written on main.pdf (1 page, 10 bytes).\n",
            0,
        );
        tex.perl_usable = false;
        set_tex(&e.core, tex);
        // Recalcul de la recette effective (repli directPdf).
        let p = e.core.require_project().unwrap();
        let root = e.core.refresh_root(&p, false);
        assert_eq!(root.recipe, RecipeId::DirectPdf);
        let recipes = cartouche_lib::compile::recipes::list(&e.core.tex(), ".build");
        assert_eq!(
            recipes
                .iter()
                .find(|r| r.id == RecipeId::LatexmkPdf)
                .unwrap()
                .unavailable_reason
                .as_deref(),
            Some(cartouche_lib::compile::recipes::PERL_MISSING)
        );
        e.core
            .compile
            .start(&build(CompileTrigger::ManualNoView))
            .unwrap();
        assert!(wait_for(|| !finished(&e.rec).is_empty(), 10_000).await);
        let r = &finished(&e.rec)[0];
        assert_eq!(
            (r.recipe, r.status),
            (RecipeId::DirectPdf, CompileStatusKind::Success)
        );
        assert_eq!(r.counts, DiagnosticCounts::default());
        // Nettoyage : auxiliaires supprimés, PDF conservé.
        e.core
            .compile
            .start(&CompileStartReq {
                kind: CompileKind::Clean,
                trigger: CompileTrigger::Manual,
                recipe: None,
                root_rel: None,
            })
            .unwrap();
        assert!(wait_for(|| finished(&e.rec).len() >= 2, 5000).await);
        assert!(!dir.join(".build/main.log").exists());
        assert!(dir.join(".build/main.pdf").exists());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn agent_writes_trigger_one_external_compile() {
        let e = env_with("simple");
        let dir = e.project_dir("simple");
        e.core.open_project(&dir.to_string_lossy()).unwrap();
        set_tex(
            &e.core,
            fake_texlive(&e.tmp.path().join("tex"), "(./main.tex)\n", 0),
        );
        e.core
            .settings
            .lock()
            .apply_patch(
                SettingsScope::User,
                &serde_json::json!({"compile.externalQuietMs": 400})
                    .as_object()
                    .unwrap()
                    .clone(),
            )
            .unwrap();
        tokio::time::sleep(Duration::from_millis(200)).await;
        // Rafale d'un agent : 30 écritures en ~1,5 s.
        for i in 0..30 {
            std::fs::write(
                dir.join("main.tex"),
                format!("\\documentclass{{article}}\\begin{{document}}{i}\\end{{document}}\n"),
            )
            .unwrap();
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert!(wait_for(|| !finished(&e.rec).is_empty(), 10_000).await);
        tokio::time::sleep(Duration::from_millis(800)).await;
        let started = e.rec.of(events::COMPILE_STARTED);
        assert_eq!(started.len(), 1, "une seule compilation externe (CMP-10)");
        assert_eq!(started[0]["trigger"], "external");
        // Écritures de la sortie : ignorées (pas de nouvelle compilation).
        e.rec.clear();
        std::fs::write(dir.join(".build/x.aux"), "x").unwrap();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert!(e.rec.of(events::COMPILE_STARTED).is_empty());
        // autoMode = off : aucune compilation externe.
        e.core
            .settings
            .lock()
            .apply_patch(
                SettingsScope::User,
                &serde_json::json!({"compile.autoMode": "off"})
                    .as_object()
                    .unwrap()
                    .clone(),
            )
            .unwrap();
        std::fs::write(dir.join("main.tex"), "x").unwrap();
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert!(e.rec.of(events::COMPILE_STARTED).is_empty());
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn search_and_replace_through_core() {
        let e = env_with("multifile");
        let dir = e.project_dir("multifile");
        e.core.open_project(&dir.to_string_lossy()).unwrap();
        let req = SearchReq {
            query: "chapter".into(),
            is_regex: false,
            case_sensitive: true,
            whole_word: true,
            scope: SearchScope::Project,
            open_rels: vec![],
            include_globs: vec!["**/*.tex".into()],
            exclude_globs: vec![],
            max_results: 100,
        };
        let ack = cartouche_lib::ipc::commands::search::start_search(&e.core, req.clone()).unwrap();
        assert!(wait_for(|| !e.rec.of(events::SEARCH_DONE).is_empty(), 3000).await);
        let done = &e.rec.of(events::SEARCH_DONE)[0];
        assert_eq!(done["jobId"], ack.job_id.as_str());
        assert_eq!(done["totalMatches"], 2);
        assert_eq!(e.rec.of(events::SEARCH_RESULTS).len(), 2);
        let r = cartouche_lib::search::replace(
            &dir,
            &ReplaceReq {
                search: req,
                replacement: "section".into(),
                rels: vec!["chapitres/intro.tex".into()],
            },
            &e.core.selfw,
        )
        .unwrap();
        assert_eq!(r.replacements, 1);
        assert!(
            std::fs::read_to_string(dir.join("chapitres/intro.tex"))
                .unwrap()
                .starts_with("\\section{Introduction}")
        );
    }
}

/// Intégration (Track B, note 4) : `env_detect { force: false }` sur un cache valide renvoie le
/// rapport sans réémettre `env://item` ; `force: true` émet les événements progressifs.
#[tokio::test(flavor = "multi_thread")]
async fn env_detect_cached_is_silent_forced_emits() {
    let e = env_with("simple");
    let first = e.core.env_detect(true).await;
    assert!(
        !e.rec.of("env://item").is_empty(),
        "détection forcée : événements attendus"
    );
    e.rec.clear();
    let cached = e.core.env_detect(false).await;
    assert_eq!(cached.items.len(), first.items.len());
    assert!(
        e.rec.of("env://item").is_empty(),
        "rapport en cache : aucun env://item"
    );
}
