// SPDX-License-Identifier: GPL-3.0-or-later
//! Profils de terminal (TRM-03, TRM-04) : profils intégrés, profils
//! utilisateur (`terminal.profiles`), résolution des exécutables (cache 30 s).

use std::collections::BTreeMap;
use std::path::PathBuf;

use crate::ipc::types::*;
use crate::proc::resolve::{Fs, RealFs, resolve_program};

pub const PWSH_UTF8: &str =
    "[Console]::OutputEncoding=[Console]::InputEncoding=[Text.UTF8Encoding]::new($false)";

fn cfg(
    id: &str,
    label: &str,
    command: &str,
    args: &[&str],
    submenu: Vec<ProfileSubmenu>,
) -> TerminalProfileConfig {
    TerminalProfileConfig {
        id: id.into(),
        label: label.into(),
        command: command.into(),
        args: args.iter().map(|s| s.to_string()).collect(),
        env: BTreeMap::new(),
        cwd: ProfileCwd::ProjectDir,
        submenu,
    }
}

/// Profils intégrés. `chat_model` sert aux sous-menus Ollama.
pub fn builtin(chat_model: Option<&str>) -> Vec<TerminalProfileConfig> {
    let model = chat_model.unwrap_or("qwen3.5:4b");
    let mut v = Vec::new();
    if cfg!(windows) {
        v.push(cfg(
            "powershell",
            "PowerShell",
            "pwsh",
            &["-NoLogo", "-NoExit", "-Command", PWSH_UTF8],
            vec![],
        ));
        v.push(cfg("cmd", "cmd", "cmd", &["/K", "chcp 65001 >NUL"], vec![]));
        v.push(cfg(
            "ollama",
            "Ollama",
            "pwsh",
            &[
                "-NoLogo",
                "-NoExit",
                "-Command",
                &format!("{PWSH_UTF8}; ollama ps"),
            ],
            vec![
                ProfileSubmenu {
                    label: "ollama serve".into(),
                    args: vec![
                        "-NoLogo".into(),
                        "-NoExit".into(),
                        "-Command".into(),
                        "ollama serve".into(),
                    ],
                },
                ProfileSubmenu {
                    label: format!("ollama run {model}"),
                    args: vec![
                        "-NoLogo".into(),
                        "-NoExit".into(),
                        "-Command".into(),
                        format!("ollama run {model}"),
                    ],
                },
                ProfileSubmenu {
                    label: format!("ollama launch claude --model {model}"),
                    args: vec![
                        "-NoLogo".into(),
                        "-NoExit".into(),
                        "-Command".into(),
                        format!("ollama launch claude --model {model}"),
                    ],
                },
            ],
        ));
    } else {
        // Équivalents Unix pour le développement (pas livrés au MVP).
        v.push(cfg(
            "powershell",
            "PowerShell",
            "pwsh",
            &["-NoLogo", "-NoExit"],
            vec![],
        ));
        v.push(cfg("cmd", "Shell", "bash", &["-l"], vec![]));
        v.push(cfg(
            "ollama",
            "Ollama",
            "bash",
            &["-lc", "ollama ps; exec bash -l"],
            vec![
                ProfileSubmenu {
                    label: "ollama serve".into(),
                    args: vec!["-lc".into(), "ollama serve".into()],
                },
                ProfileSubmenu {
                    label: format!("ollama run {model}"),
                    args: vec!["-lc".into(), format!("ollama run {model}")],
                },
            ],
        ));
    }
    v.push(cfg("claude", "Claude Code", "claude", &[], vec![]));
    v.push(cfg("codex", "Codex", "codex", &[], vec![]));
    v
}

/// Emplacements connus par commande (TRM-04).
pub fn known_locations(command: &str) -> Vec<&'static str> {
    match command {
        "pwsh" => vec![
            "%ProgramFiles%\\PowerShell\\7\\pwsh.exe",
            "%LOCALAPPDATA%\\Microsoft\\WindowsApps\\pwsh.exe",
        ],
        "powershell" => vec!["%SystemRoot%\\System32\\WindowsPowerShell\\v1.0\\powershell.exe"],
        "cmd" => vec!["%SystemRoot%\\System32\\cmd.exe"],
        "ollama" => vec!["%LOCALAPPDATA%\\Programs\\Ollama\\ollama.exe"],
        "claude" => vec![
            "%APPDATA%\\npm\\claude.cmd",
            "%USERPROFILE%\\.local\\bin\\claude.exe",
            "%USERPROFILE%/.local/bin/claude",
            "%USERPROFILE%/.claude/local/claude",
        ],
        "codex" => vec![
            "%APPDATA%\\npm\\codex.cmd",
            "%USERPROFILE%/.local/bin/codex",
        ],
        _ => vec![],
    }
}

/// Fusion : les profils utilisateur remplacent un profil intégré de même `id`.
pub fn merged(
    user: &[TerminalProfileConfig],
    chat_model: Option<&str>,
) -> Vec<(TerminalProfileConfig, bool)> {
    let mut out: Vec<(TerminalProfileConfig, bool)> =
        builtin(chat_model).into_iter().map(|p| (p, true)).collect();
    for u in user {
        match out.iter_mut().find(|(p, _)| p.id == u.id) {
            Some(slot) => *slot = (u.clone(), false),
            None => out.push((u.clone(), false)),
        }
    }
    out
}

/// Résout l'exécutable d'un profil ; repli PowerShell 7 vers Windows PowerShell 5.1.
pub fn resolve(fs: &dyn Fs, p: &TerminalProfileConfig) -> Option<PathBuf> {
    if let Some(x) = resolve_program(fs, &p.command, &known_locations(&p.command)) {
        return Some(x);
    }
    if p.command == "pwsh" {
        let alt = if cfg!(windows) { "powershell" } else { "bash" };
        return resolve_program(fs, alt, &known_locations(alt));
    }
    None
}

pub fn to_profile(fs: &dyn Fs, p: &TerminalProfileConfig, builtin: bool) -> TerminalProfile {
    let exe = resolve(fs, p);
    let reason = if exe.is_none() {
        Some(format!(
            "{} introuvable dans le PATH, voir Réglages > Agents.",
            p.command
        ))
    } else {
        None
    };
    TerminalProfile {
        id: p.id.clone(),
        label: p.label.clone(),
        command: p.command.clone(),
        args: p.args.clone(),
        env: p.env.clone(),
        cwd: p.cwd,
        submenu: p.submenu.clone(),
        builtin,
        available: exe.is_some(),
        resolved_exe: exe.as_deref().map(crate::files::paths::display_abs),
        unavailable_reason: reason,
    }
}

/// Cache de 30 s de la résolution.
#[derive(Default)]
pub struct ProfileCache {
    inner: parking_lot::Mutex<Option<(std::time::Instant, String, Vec<TerminalProfile>)>>,
}

impl ProfileCache {
    pub fn get(
        &self,
        user: &[TerminalProfileConfig],
        chat_model: Option<&str>,
    ) -> Vec<TerminalProfile> {
        let key = serde_json::to_string(&(user, chat_model)).unwrap_or_default();
        let mut c = self.inner.lock();
        if let Some((t, k, v)) = c.as_ref()
            && t.elapsed() < std::time::Duration::from_secs(30)
            && *k == key
        {
            return v.clone();
        }
        let v: Vec<TerminalProfile> = merged(user, chat_model)
            .iter()
            .map(|(p, b)| to_profile(&RealFs, p, *b))
            .collect();
        *c = Some((std::time::Instant::now(), key, v.clone()));
        v
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtins_and_override() {
        let b = builtin(Some("qwen3.5:9b"));
        let ids: Vec<&str> = b.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, vec!["powershell", "cmd", "ollama", "claude", "codex"]);
        let ol = b.iter().find(|p| p.id == "ollama").unwrap();
        assert!(
            ol.submenu
                .iter()
                .any(|s| s.label == "ollama run qwen3.5:9b")
        );
        if cfg!(windows) {
            assert!(b[0].args.iter().any(|a| a.contains("UTF8Encoding")));
            assert_eq!(b[1].args, vec!["/K", "chcp 65001 >NUL"]);
        }
        let user = vec![TerminalProfileConfig {
            id: "claude".into(),
            label: "Claude (opus)".into(),
            command: "claude".into(),
            args: vec!["--model".into(), "opus".into()],
            env: BTreeMap::new(),
            cwd: ProfileCwd::RootDocDir,
            submenu: vec![],
        }];
        let m = merged(&user, None);
        assert_eq!(m.len(), 5);
        let c = m.iter().find(|(p, _)| p.id == "claude").unwrap();
        assert!(!c.1);
        assert_eq!(c.0.args, vec!["--model", "opus"]);
    }

    #[test]
    fn unavailable_reason() {
        let p = TerminalProfileConfig {
            id: "x".into(),
            label: "X".into(),
            command: "cartouche-absent-cli".into(),
            args: vec![],
            env: BTreeMap::new(),
            cwd: ProfileCwd::Home,
            submenu: vec![],
        };
        let t = to_profile(&RealFs, &p, false);
        assert!(!t.available);
        assert_eq!(
            t.unavailable_reason.as_deref(),
            Some("cartouche-absent-cli introuvable dans le PATH, voir Réglages > Agents.")
        );
    }
}
