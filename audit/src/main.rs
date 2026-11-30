// SPDX-License-Identifier: GPL-3.0-or-later
//! CLI du harnais d'audit (Palier 3). Exécutable `cartouche-audit`.
//! Externe au binaire Cartouche : il peut tourner sans que l'application
//! Tauri soit installée.

use std::path::PathBuf;
use std::sync::Arc;

use cartouche_audit::agents::dependencies::DependenciesAgent;
use cartouche_audit::agents::echo::EchoAgent;
use cartouche_audit::agents::performance::PerformanceAgent;
use cartouche_audit::agents::quality::QualityAgent;
use cartouche_audit::agents::security::SecurityAgent;
use cartouche_audit::orchestrator::Orchestrator;
use cartouche_audit::{Agent, AuditContext, Level, LlmConfig, llm, report, trace};
use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "cartouche-audit",
    about = "Harnais multi-agents d'audit externe au binaire Cartouche (Palier 3).",
    version
)]
struct Cli {
    /// Niveau d'audit : 1 passif, 2 approfondi (LLM), 3 propositions.
    #[arg(long, default_value_t = 1)]
    level: u8,

    /// Racine du dépôt à auditer. Défaut : répertoire courant.
    #[arg(long)]
    repo: Option<PathBuf>,

    /// Dossier de sortie. Défaut : `<repo>/.audit/<horodatage>/`.
    #[arg(long)]
    out: Option<PathBuf>,

    /// Base de connaissances SQLite (Palier 2), utilisée par l'agent dépendances.
    #[arg(long)]
    kb: Option<PathBuf>,

    /// Liste des agents à activer. Vide = tous (echo, security, quality, dependencies, performance).
    #[arg(long, value_delimiter = ',')]
    only: Vec<String>,

    /// Hôte Ollama pour le raisonnement N2+. Exemple : http://127.0.0.1:11434.
    #[arg(long)]
    llm_host: Option<String>,

    /// Modèle Ollama utilisé pour le raisonnement N2+. Défaut : $CARTOUCHE_AUDIT_MODEL ou `llama3.2`.
    #[arg(long)]
    llm_model: Option<String>,

    /// Ne produit que `run.json`, pas le `report.md` humain.
    #[arg(long)]
    json_only: bool,
}

fn main() -> std::process::ExitCode {
    init_tracing();
    let cli = Cli::parse();

    let level = match Level::from_u8(cli.level) {
        Some(l) => l,
        None => {
            eprintln!(
                "Niveau invalide : {}. Attendu 1, 2 ou 3 (le Palier 3 ne couvre pas 4-5).",
                cli.level
            );
            return std::process::ExitCode::from(2);
        }
    };

    let repo = cli
        .repo
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));

    let trace_dir = match cli.out {
        Some(p) => {
            if let Err(e) = std::fs::create_dir_all(&p) {
                eprintln!("Création du dossier de sortie impossible : {e}");
                return std::process::ExitCode::from(2);
            }
            p
        }
        None => match trace::default_run_dir(&repo) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("Création du dossier de trace impossible : {e}");
                return std::process::ExitCode::from(2);
            }
        },
    };

    let llm_model = cli
        .llm_model
        .or_else(|| {
            std::env::var(llm::ENV_MODEL)
                .ok()
                .filter(|v| !v.trim().is_empty())
        })
        .unwrap_or_else(|| llm::DEFAULT_MODEL.to_string());
    let llm_cfg = cli.llm_host.map(|host| LlmConfig {
        host,
        model: llm_model,
    });
    let ctx = AuditContext {
        repo: repo.clone(),
        level,
        trace_dir: trace_dir.clone(),
        kb_path: cli.kb,
        llm: llm_cfg,
    };

    let agents: Vec<Arc<dyn Agent>> = build_agents(&cli.only);
    if agents.is_empty() {
        eprintln!(
            "Aucun agent activé. Agents disponibles : echo, security, quality, dependencies, performance."
        );
        return std::process::ExitCode::from(2);
    }

    tracing::info!(
        level = level.as_u8(),
        repo = %repo.display(),
        agents = agents.len(),
        "lancement de l'audit"
    );
    let result = match Orchestrator::run(level, &agents, &ctx) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Orchestrateur : {e}");
            return std::process::ExitCode::from(2);
        }
    };

    let write_result = if cli.json_only {
        let json = serde_json::to_string_pretty(&result).unwrap_or_default();
        std::fs::write(trace_dir.join("run.json"), json)
    } else {
        report::write(&trace_dir, &result).map_err(std::io::Error::other)
    };
    if let Err(e) = write_result {
        eprintln!("Écriture du rapport impossible : {e}");
        return std::process::ExitCode::from(2);
    }
    trace::update_latest_link(&repo, &trace_dir);

    if !cli.json_only {
        println!("Rapport : {}", trace_dir.join("report.md").display());
    }
    println!("JSON    : {}", trace_dir.join("run.json").display());
    if result.has_blocking() {
        std::process::ExitCode::from(1)
    } else {
        std::process::ExitCode::SUCCESS
    }
}

fn build_agents(only: &[String]) -> Vec<Arc<dyn Agent>> {
    let all: Vec<(String, Arc<dyn Agent>)> = vec![
        ("echo".to_string(), Arc::new(EchoAgent)),
        ("security".to_string(), Arc::new(SecurityAgent)),
        ("quality".to_string(), Arc::new(QualityAgent)),
        ("dependencies".to_string(), Arc::new(DependenciesAgent)),
        ("performance".to_string(), Arc::new(PerformanceAgent)),
    ];
    if only.is_empty() {
        all.into_iter().map(|(_, a)| a).collect()
    } else {
        let wanted: std::collections::HashSet<&str> = only
            .iter()
            .map(|s| match s.as_str() {
                "perf" => "performance",
                "deps" => "dependencies",
                other => other,
            })
            .collect();
        all.into_iter()
            .filter(|(name, _)| wanted.contains(name.as_str()))
            .map(|(_, a)| a)
            .collect()
    }
}

fn init_tracing() {
    use tracing_subscriber::{EnvFilter, fmt, prelude::*};
    let filter =
        EnvFilter::try_from_env("CARTOUCHE_AUDIT_LOG").unwrap_or_else(|_| EnvFilter::new("info"));
    let _ = tracing_subscriber::registry()
        .with(filter)
        .with(fmt::layer().with_writer(std::io::stderr))
        .try_init();
}
