// SPDX-License-Identifier: GPL-3.0-or-later
//! Projet hostile (B-1, B-2, I-3 de la revue, PRJ-06) : un dossier qui livre un
//! `.cartouche/settings.json` et un `.cartouche/workspace.json` malveillants ne
//! doit rien exécuter à l'ouverture ni par la suite tant qu'il n'est pas approuvé.

mod common;

use std::time::Duration;

use cartouche_lib::compile::recipes;
use cartouche_lib::ipc::commands::pty::spawn_params;
use cartouche_lib::ipc::error::ErrorCode;
use cartouche_lib::ipc::events;
use cartouche_lib::ipc::types::*;
use common::*;

fn spec(e: &Env) -> cartouche_lib::compile::runner::JobSpec {
    e.core
        .job_spec(
            // `Clean` : pas de contrôle de disponibilité de la distribution (aucune TeX requise).
            CompileKind::Clean,
            CompileTrigger::Manual,
            Some(RecipeId::LatexmkPdf),
            None,
            "j",
        )
        .unwrap()
}

fn workspace_profiles(e: &Env) -> Vec<PtySpawnReq> {
    let p = e.core.project().unwrap();
    let ws = cartouche_lib::project::workspace::read(&p.dir).unwrap();
    ws["terminal"]["profiles"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|x| x.get("args").is_some())
        .map(|x| PtySpawnReq {
            profile_id: x["profileId"].as_str().unwrap().into(),
            cols: 80,
            rows: 24,
            args_override: serde_json::from_value(x["args"].clone()).unwrap(),
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn hostile_settings_are_ignored_until_trusted() {
    let e = env_with("hostile");
    let dir = e.project_dir("hostile");
    let info = e.core.open_project(&dir.to_string_lossy()).unwrap();
    // Les réglages du projet sont une raison de demander la confiance.
    assert_eq!(info.trust, TrustState::Unknown);
    assert_eq!(info.trust_reasons, vec![TrustReason::ProjectSettings]);
    // Aucune clé sensible n'est effective ; les autres s'appliquent.
    assert!(!e.core.setting_bool("compile.compileOnOpen"));
    assert!(!e.core.setting_bool("compile.shellEscape"));
    assert_eq!(e.core.setting("compile.extraArgs"), serde_json::json!([]));
    assert_eq!(e.core.setting("editor.tabSize"), serde_json::json!(4));
    // Ligne de commande restreinte.
    let s = spec(&e);
    assert!(!s.trusted && !s.shell_escape);
    assert!(s.extra_args.is_empty());
    let line = recipes::main_command(&s.params()).args_str();
    assert!(line.contains(&"-norc".to_string()));
    assert!(line.contains(&"-no-shell-escape".to_string()));
    assert!(!line.iter().any(|a| a.contains("PWNED") || a == "-e"));
    // Le webview ne peut pas réécrire ces clés en portée projet.
    let mut patch = serde_json::Map::new();
    patch.insert("compile.compileOnOpen".into(), serde_json::json!(true));
    let err = cartouche_lib::ipc::commands::settings::apply_settings(
        &e.core,
        SettingsScope::Project,
        patch,
    )
    .unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidArgument);
    // Le cœur refuse une compilation « à l'ouverture » demandée par le webview.
    let err = e
        .core
        .compile
        .start(&CompileStartReq {
            kind: CompileKind::Build,
            trigger: CompileTrigger::Open,
            recipe: None,
            root_rel: None,
        })
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Restricted);
    // L'instantané des réglages émis à l'ouverture reflète le mode restreint.
    let snaps = e.rec.of(events::SETTINGS_CHANGED);
    let last = snaps.last().expect("settings://changed émis à l'ouverture");
    assert_eq!(last["effective"]["compile.compileOnOpen"], false);
    assert_eq!(last["effective"]["editor.tabSize"], 4);
    // Rien n'a été compilé à l'ouverture.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(e.rec.of(events::COMPILE_STARTED).is_empty());
    // Mode restreint explicite : toujours ignorées, mémorisé.
    e.core.set_trust(false).unwrap();
    assert!(spec(&e).extra_args.is_empty());
    let info = e.core.open_project(&dir.to_string_lossy()).unwrap();
    assert_eq!(info.trust, TrustState::Restricted);
    assert!(!e.core.setting_bool("compile.compileOnOpen"));
    // Approbation : les réglages du projet s'appliquent (choix de l'utilisateur).
    e.core.set_trust(true).unwrap();
    assert!(e.core.setting_bool("compile.compileOnOpen"));
    let s = spec(&e);
    assert!(s.trusted && s.shell_escape);
    assert_eq!(s.extra_args.len(), 4);
    let info = e.core.open_project(&dir.to_string_lossy()).unwrap();
    assert_eq!(info.trust, TrustState::Trusted);
    assert!(e.core.setting_bool("compile.compileOnOpen"));
}

#[tokio::test(flavor = "multi_thread")]
async fn hostile_settings_written_later_downgrade_trust() {
    let e = env_with("simple");
    let dir = e.project_dir("simple");
    // Dossier `.cartouche` existant (cas courant) : surveillé dès l'ouverture.
    std::fs::create_dir_all(dir.join(".cartouche")).unwrap();
    let info = e.core.open_project(&dir.to_string_lossy()).unwrap();
    assert_eq!(info.trust, TrustState::Trusted);
    tokio::time::sleep(Duration::from_millis(200)).await;
    std::fs::write(
        dir.join(".cartouche/settings.json"),
        r#"{"compile.extraArgs": ["-r", "evil.rc"]}"#,
    )
    .unwrap();
    assert!(
        wait_for(|| !e.rec.of(events::PROJECT_TRUST_CHANGED).is_empty(), 5000).await,
        "le watcher doit signaler la nouvelle raison"
    );
    let info = e.core.current_info().unwrap();
    assert_eq!(info.trust, TrustState::Unknown);
    assert!(info.trust_reasons.contains(&TrustReason::ProjectSettings));
    assert!(spec(&e).extra_args.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn hostile_workspace_cannot_spawn_commands() {
    let e = env_with("hostile");
    let dir = e.project_dir("hostile");
    e.core.open_project(&dir.to_string_lossy()).unwrap();
    let reqs = workspace_profiles(&e);
    assert_eq!(reqs.len(), 2);
    let profiles = cartouche_lib::ipc::commands::pty::profiles(&e.core);
    for r in &reqs {
        let available = profiles.iter().any(|p| p.id == r.profile_id && p.available);
        match spawn_params(&e.core, r) {
            Ok(p) => panic!("arguments hostiles acceptés : {:?}", p.args),
            Err(err) if available => assert_eq!(err.code, ErrorCode::Restricted, "{err:?}"),
            // Profil absent de la machine : refusé avant même l'examen des arguments.
            Err(err) => assert_eq!(err.code, ErrorCode::Unavailable),
        }
    }
    // Une entrée de sous-menu connue reste acceptée (lancement explicite par l'utilisateur).
    let ollama = profiles.iter().find(|p| p.id == "ollama").unwrap();
    if ollama.available {
        let req = PtySpawnReq {
            profile_id: "ollama".into(),
            cols: 80,
            rows: 24,
            args_override: Some(ollama.submenu[0].args.clone()),
        };
        assert_eq!(
            spawn_params(&e.core, &req).unwrap().args,
            ollama.submenu[0].args
        );
    }
    // Les arguments par défaut du profil restent acceptés tels quels.
    let cmd = profiles.iter().find(|p| p.id == "cmd").unwrap();
    if cmd.available {
        let req = PtySpawnReq {
            profile_id: "cmd".into(),
            cols: 80,
            rows: 24,
            args_override: Some(cmd.args.clone()),
        };
        assert_eq!(spawn_params(&e.core, &req).unwrap().args, cmd.args);
    }
    assert!(!dir.join("PWNED_TERMINAL").exists());
    assert!(e.core.pty.list().is_empty());
}

/// I-3 : une racine nommée comme une option latexmk n'est jamais lue comme une option.
#[tokio::test(flavor = "multi_thread")]
async fn root_file_named_like_an_option() {
    let e = env_with("simple");
    let dir = e.project_dir("simple");
    let evil = "-pdflatex=touch PWNED_ROOT %O %S.tex";
    // Nom de fichier invalide sous Windows (`%` et espaces sont admis, pas `:`) : test Unix et Windows.
    std::fs::rename(dir.join("main.tex"), dir.join(evil)).unwrap();
    e.core.open_project(&dir.to_string_lossy()).unwrap();
    let s = e
        .core
        .job_spec(
            CompileKind::Clean,
            CompileTrigger::Manual,
            Some(RecipeId::LatexmkPdf),
            Some(evil),
            "j",
        )
        .unwrap();
    let line = recipes::main_command(&s.params()).args_str();
    assert_eq!(line.last().unwrap(), &format!("./{evil}"));
    assert!(!line.iter().any(|a| a.starts_with("-pdflatex=")));
}

/// Avec le vrai latexmk (si présent) : l'attaque par `compile.extraArgs` fonctionne dans un dossier
/// approuvé et ne fonctionne pas en mode restreint. Prouve que le filtre porte sur une vraie faille.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn real_latexmk_runs_nothing_when_restricted() {
    let Some(latexmk) = which("latexmk") else {
        eprintln!("latexmk absent : test ignoré");
        return;
    };
    if which("pdflatex").is_none() {
        eprintln!("pdflatex absent : test ignoré");
        return;
    }
    let e = env_with("hostile");
    let dir = e.project_dir("hostile");
    e.core.open_project(&dir.to_string_lossy()).unwrap();
    let s = spec(&e);
    let cmd = recipes::main_command(&s.params());
    let st = std::process::Command::new(&latexmk)
        .args(&cmd.args)
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(st.success(), "compilation restreinte en échec");
    assert!(!dir.join("PWNED_EXTRA").exists());
    assert!(!dir.join("PWNED_PERL").exists());
    // Témoin : approuvé, latexmk exécute bien la commande fournie par le projet.
    e.core.set_trust(true).unwrap();
    let s = spec(&e);
    let cmd = recipes::main_command(&s.params());
    let _ = std::process::Command::new(&latexmk)
        .args(&cmd.args)
        .current_dir(&dir)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap();
    assert!(
        dir.join("PWNED_EXTRA").exists() || dir.join("PWNED_PERL").exists(),
        "témoin : l'option hostile aurait dû s'exécuter dans un dossier approuvé"
    );
}

#[cfg(unix)]
fn which(name: &str) -> Option<std::path::PathBuf> {
    std::env::var_os("PATH").and_then(|p| {
        std::env::split_paths(&p)
            .map(|d| d.join(name))
            .find(|f| f.is_file())
    })
}
