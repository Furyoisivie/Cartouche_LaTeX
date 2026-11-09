// SPDX-License-Identifier: GPL-3.0-or-later
//! Terminal : profils, variables injectées, UTF-8, rattachement, arrêt (TRM-01, 04, 09).
//! Sous Windows : `cmd.exe /c chcp 65001 & echo é€` via ConPTY (7.3).
//!
//! Les arguments de test ne passent pas par `argsOverride`, que le cœur limite aux entrées du
//! sous-menu du profil (B-1) : on part des paramètres résolus du profil (exécutable, cwd, variables
//! injectées) et on remplace les arguments directement dans `SpawnParams`.

mod common;

use std::sync::Arc;

use cartouche_lib::ipc::events;
use cartouche_lib::ipc::types::*;
use cartouche_lib::pty::PtyOutput;
use common::*;
use parking_lot::Mutex;

#[derive(Default)]
struct Buf(Mutex<Vec<u8>>);
impl PtyOutput for Buf {
    fn send(&self, d: &[u8]) -> bool {
        self.0.lock().extend_from_slice(d);
        true
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn profiles_listed_with_availability() {
    let e = env_with("simple");
    let p = cartouche_lib::ipc::commands::pty::profiles(&e.core);
    let ids: Vec<&str> = p.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(ids, vec!["powershell", "cmd", "ollama", "claude", "codex"]);
    for x in &p {
        assert_eq!(x.available, x.resolved_exe.is_some());
        assert_eq!(x.available, x.unavailable_reason.is_none());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn spawn_cmd_profile_with_injected_env() {
    let e = env_with("spaces dir");
    let dir = e.project_dir("spaces dir");
    e.core.open_project(&dir.to_string_lossy()).unwrap();
    let req = PtySpawnReq {
        profile_id: "cmd".into(),
        cols: 100,
        rows: 30,
        args_override: None,
    };
    let mut params = cartouche_lib::ipc::commands::pty::spawn_params(&e.core, &req).unwrap();
    params.args = if cfg!(windows) {
        // `chcp 65001` d'abord : sans lui, cmd sort en page de code OEM sous ConPTY (I-7).
        vec![
            "/c".into(),
            "chcp 65001 >NUL & echo é€ %CARTOUCHE_ROOT%".into(),
        ]
    } else {
        vec![
            "-c".into(),
            "printf 'é€ %s|%s|%s\\n' \"$CARTOUCHE_ROOT\" \"$TERM\" \"$(pwd)\"".into(),
        ]
    };
    let out = Arc::new(Buf::default());
    let s = e.core.pty.spawn(params, out.clone()).unwrap();
    assert!(s.cwd.ends_with("spaces dir"));
    if cfg!(windows) {
        // ConPTY demande d'abord la position du curseur (`ESC[6n`) et n'exécute rien avant la
        // réponse ; xterm.js répond seul dans l'application, ce faux terminal doit le faire.
        assert!(wait_for(|| out.0.lock().windows(4).any(|w| w == b"\x1b[6n"), 5000).await);
        e.core.pty.write(&s.session_id, "\x1b[1;1R").unwrap();
    }
    assert!(wait_for(|| !e.rec.of(events::PTY_EXIT).is_empty(), 5000).await);
    let text = String::from_utf8_lossy(&out.0.lock()).into_owned();
    assert!(text.contains("é€"), "{text:?}");
    assert!(
        text.contains("Mémoire 2026.tex"),
        "CARTOUCHE_ROOT injecté : {text:?}"
    );
    if cfg!(unix) {
        assert!(text.contains("xterm-256color"));
    }
    // Profil inconnu.
    let bad = PtySpawnReq {
        profile_id: "inconnu".into(),
        cols: 80,
        rows: 24,
        args_override: None,
    };
    assert_eq!(
        cartouche_lib::ipc::commands::pty::spawn_params(&e.core, &bad)
            .unwrap_err()
            .code,
        cartouche_lib::ipc::error::ErrorCode::NotFound
    );
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread")]
async fn attach_after_reload_and_kill_tree() {
    let e = env_with("simple");
    let req = PtySpawnReq {
        profile_id: "cmd".into(),
        cols: 80,
        rows: 24,
        args_override: None,
    };
    let mut params = cartouche_lib::ipc::commands::pty::spawn_params(&e.core, &req).unwrap();
    params.args = vec!["-c".into(), "echo prêt; sleep 60 & sleep 60".into()];
    let s = e.core.pty.spawn(params, Arc::new(Buf::default())).unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    // Rechargement du webview : liste puis rattachement avec le tampon.
    let list = e.core.pty.list();
    assert_eq!(list.len(), 1);
    let a = e
        .core
        .pty
        .attach(&list[0].session_id, Arc::new(Buf::default()))
        .unwrap();
    assert!(a.backlog.contains("prêt"));
    assert!(e.core.pty.foreground(&s.session_id).unwrap().running);
    e.core.shutdown();
    assert!(wait_for(|| !e.rec.of(events::PTY_EXIT).is_empty(), 5000).await);
    assert!(cartouche_lib::pty::foreground::descendants(s.pid).is_empty());
}
