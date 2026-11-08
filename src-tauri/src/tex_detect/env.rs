// SPDX-License-Identifier: GPL-3.0-or-later
//! `env_detect` : détection complète en parallèle, émission de `env://item`
//! au fur et à mesure, cache `env-cache.json` (TEX-02, ONB-01).

use std::path::PathBuf;
use std::sync::Arc;

use super::*;
use crate::ipc::events;
use crate::proc::resolve::RealFs;
use crate::state::Core;

impl Core {
    fn path_var(&self) -> String {
        std::env::var("PATH").unwrap_or_default()
    }

    pub async fn env_detect(self: &Arc<Self>, force: bool) -> EnvReport {
        let _guard = self.env_lock.lock().await;
        let bin_setting = self.setting_str("tex.binDir");
        let path_var = self.path_var();
        if !force
            && let Ok(b) = std::fs::read(self.dirs.env_cache())
            && let Ok(c) = serde_json::from_slice::<EnvCache>(&b)
            && c.is_valid(&path_var, bin_setting.as_deref())
        {
            // Rapport en cache : renvoyé sans réémettre `env://item` (le frontend lit le résultat ;
            // les événements progressifs sont réservés à une vraie détection, `force` ou cache invalide).
            *self.env.write() = Some(c.report.clone());
            return c.report;
        }
        for it in checking_items() {
            self.emitter.emit(events::ENV_ITEM, &it);
        }
        let inputs = DetectInputs {
            bin_dir_setting: bin_setting.as_ref().map(PathBuf::from),
            perl_setting: self.setting_str("tex.perlPath").map(PathBuf::from),
            tools_dir: self.dirs.tools(),
            distribution_pref: self
                .setting_str("tex.distribution")
                .unwrap_or_else(|| "auto".into()),
            hardware: self.hardware.clone(),
            ollama_host: self.setting_str("ai.ollamaHost").unwrap_or_default(),
        };
        let tools_dir = inputs.tools_dir.clone();
        let bin2 = inputs.bin_dir_setting.clone();
        let loc = tokio::task::spawn_blocking(move || {
            locate(
                &RealFs,
                bin2.as_deref(),
                None,
                &known_bin_dirs(),
                &tools_dir,
            )
        })
        .await
        .unwrap_or_default();
        let resolve = |name: &'static str| {
            let known = crate::pty::profiles::known_locations(name);
            tokio::task::spawn_blocking(move || {
                crate::proc::resolve::resolve_program(&RealFs, name, &known)
            })
        };
        let (tex, claude, codex, git, pwsh, ollama) = tokio::join!(
            probe_distribution(&inputs, &loc),
            async {
                cli_item(
                    EnvComponentId::Claude,
                    "Claude Code",
                    resolve("claude").await.ok().flatten(),
                    ("Installer Claude Code", URL_CLAUDE),
                )
                .await
            },
            async {
                cli_item(
                    EnvComponentId::Codex,
                    "Codex",
                    resolve("codex").await.ok().flatten(),
                    ("Installer Codex", URL_CODEX),
                )
                .await
            },
            async {
                cli_item(
                    EnvComponentId::Git,
                    "Git",
                    resolve("git").await.ok().flatten(),
                    ("Installer Git", URL_GIT),
                )
                .await
            },
            async {
                cli_item(
                    EnvComponentId::Pwsh,
                    "PowerShell 7",
                    resolve("pwsh").await.ok().flatten(),
                    ("Installer PowerShell 7", URL_PWSH),
                )
                .await
            },
            async {
                self.ollama
                    .configure(&inputs.ollama_host, self.setting_bool("ai.enabled"));
                self.ollama.probe().await
            }
        );
        let mut tex = tex;
        // Préférence `tex.distribution = tectonic` : Tectonic seul même si une distribution existe.
        if inputs.distribution_pref == "tectonic" && tex.tools.contains_key(&TexTool::Tectonic) {
            tex.kind = TexDistributionKind::TectonicOnly;
        }
        let mut items = tex_items(&tex);
        for it in &items {
            self.emitter.emit(events::ENV_ITEM, it);
        }
        let ol = {
            let mut it = EnvItem {
                id: EnvComponentId::Ollama,
                state: EnvState::Missing,
                label: "Ollama".into(),
                version: ollama.version.clone(),
                path: ollama.binary_path.clone(),
                detail: None,
                actions: vec![],
            };
            match ollama.state {
                OllamaState::Online => {
                    it.state = EnvState::Found;
                    it.detail = Some(format!(
                        "En cours d'exécution sur {}",
                        ollama.host.trim_start_matches("http://")
                    ));
                }
                OllamaState::Offline | OllamaState::Starting => {
                    it.state = EnvState::Warning;
                    it.detail = Some("Installé, serveur arrêté.".into());
                    it.actions.push(EnvAction::Command {
                        label: "Démarrer ollama serve".into(),
                        command: EnvCommand::OllamaStart,
                    });
                }
                OllamaState::NotInstalled => {
                    it.detail = Some("Ollama introuvable.".into());
                    it.actions.push(EnvAction::Link {
                        label: "Installer Ollama".into(),
                        url: URL_OLLAMA.into(),
                    });
                }
            }
            it
        };
        let hw = hardware_item(&inputs.hardware);
        for it in [&ol, &claude, &codex, &git, &pwsh, &hw] {
            self.emitter.emit(events::ENV_ITEM, it);
        }
        items.extend([ol, claude, codex, git, pwsh, hw]);
        let report = EnvReport {
            items,
            tex,
            hardware: inputs.hardware,
            detected_at_ms: now_ms(),
        };
        *self.env.write() = Some(report.clone());
        // Cache invalidé si le PATH, tex.binDir ou les exécutables changent.
        let stamps: Vec<(String, i64)> = report
            .tex
            .tools
            .values()
            .map(|p| (p.clone(), exe_stamp(std::path::Path::new(p))))
            .collect();
        let cache = EnvCache {
            path_var,
            bin_dir_setting: bin_setting,
            stamps,
            report: report.clone(),
        };
        if let Ok(b) = serde_json::to_vec_pretty(&cache) {
            let _ = crate::files::atomic::write_atomic(&self.dirs.env_cache(), &b);
        }
        // La recette effective dépend de la distribution.
        if let Some(p) = self.project() {
            self.refresh_root(&p, false);
        }
        report
    }
}
