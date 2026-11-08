// SPDX-License-Identifier: GPL-3.0-or-later
//! Exécution d'une compilation : trait [`Runner`] (simulable en test),
//! exécuteur réel (latexmk, Tectonic, recette directe, bibliographie,
//! nettoyage) et lancement d'un processus avec blocage et annulation.

use std::ffi::OsString;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use regex::Regex;
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::recipes::{self, Cmd, CmdParams};
use super::stall::StallTimer;
use crate::ipc::types::*;

/// Tout ce qu'il faut pour exécuter un job, calculé au démarrage.
#[derive(Debug, Clone)]
pub struct JobSpec {
    pub job_id: String,
    pub kind: CompileKind,
    pub trigger: CompileTrigger,
    pub recipe: RecipeId,
    /// Racine relative au projet.
    pub root_rel: String,
    pub project_dir: PathBuf,
    /// Dossier de la racine (dossier de travail des outils).
    pub root_dir: PathBuf,
    /// Nom de fichier de la racine (`main.tex`).
    pub root_file: String,
    /// Dossier de sortie relatif au dossier de la racine.
    pub out_dir: String,
    pub tex: TexDistribution,
    pub trusted: bool,
    pub shell_escape: bool,
    pub extra_args: Vec<String>,
    pub stall_timeout: Duration,
    pub miktex_enable_installer: bool,
    pub bib_program: Option<texmeta::BibProgram>,
    /// La racine déclare une bibliographie (`\bibliography`, `\addbibresource`).
    pub has_bibliography: bool,
    /// Fichiers `.bib` du graphe d'inclusion (chemins absolus).
    pub bib_files: Vec<PathBuf>,
    /// Sous-dossiers (relatifs au dossier de la racine) des fichiers inclus :
    /// créés dans `outDir` avant la compilation, car pdfTeX ne crée pas les
    /// dossiers des `.aux` de `\include{chap/x}`.
    pub include_dirs: Vec<String>,
    pub copy_pdf_to_root_dir: bool,
}

impl JobSpec {
    pub fn stem(&self) -> String {
        Path::new(&self.root_file)
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "main".into())
    }
    pub fn out_abs(&self) -> PathBuf {
        self.root_dir.join(&self.out_dir)
    }
    pub fn out_file(&self, ext: &str) -> PathBuf {
        self.out_abs().join(format!("{}.{ext}", self.stem()))
    }
    pub fn params(&self) -> CmdParams<'_> {
        CmdParams {
            recipe: self.recipe,
            tex: &self.tex,
            root_file: &self.root_file,
            out_dir: &self.out_dir,
            trusted: self.trusted,
            shell_escape: self.shell_escape,
            extra_args: &self.extra_args,
            miktex_enable_installer: self.miktex_enable_installer,
        }
    }
    pub fn bin_dir(&self) -> Option<PathBuf> {
        self.tex.bin_dir.as_ref().map(PathBuf::from)
    }
}

/// Retours d'un job en cours vers le service (événements).
pub trait JobSink: Send + Sync {
    fn phase(&self, phase: CompilePhase, pass: Option<u32>);
    fn line(&self, stream: OutputStream, line: &str);
    fn output(&self, stream: OutputStream, chunk: &str);
    fn package(&self, package: &str, state: PackageInstallState);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecStatus {
    Exited,
    Cancelled,
    Stalled,
    SpawnError,
}

/// Résultat d'une exécution de job.
#[derive(Debug, Clone)]
pub struct RunOutcome {
    pub status: ExecStatus,
    pub exit_code: Option<i32>,
    /// Ligne de commande principale (affichée dans `compile://started`).
    pub command_line: String,
    /// Sortie standard et d'erreur cumulées (8 Mio max), pour latexmk et Tectonic.
    pub console: String,
    pub message: Option<String>,
    /// Le PDF est à jour sans avoir été réécrit (latexmk "up-to-date").
    pub up_to_date: bool,
}

pub type BoxFut<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Exécuteur de jobs (réel ou simulé).
pub trait Runner: Send + Sync + 'static {
    /// Ligne de commande annoncée avant le lancement.
    fn command_line(&self, spec: &JobSpec) -> String;
    fn run<'a>(
        &'a self,
        spec: &'a JobSpec,
        sink: Arc<dyn JobSink>,
        cancel: CancellationToken,
    ) -> BoxFut<'a, RunOutcome>;
}

pub const CONSOLE_MAX: usize = 8 * 1024 * 1024;

/// Résultat d'un processus.
#[derive(Debug, Clone)]
pub struct ExecResult {
    pub status: ExecStatus,
    pub exit_code: Option<i32>,
    pub output: String,
    pub error: Option<String>,
}

fn latexmk_phase_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"Run number (\d+) of rule '([^']+)'").unwrap())
}

fn installed_re() -> &'static Regex {
    static R: std::sync::OnceLock<Regex> = std::sync::OnceLock::new();
    R.get_or_init(|| Regex::new(r"^(?:\[\S+\]\s*)?([A-Za-z0-9_.-]+) installed\.?$").unwrap())
}

/// Phase signalée par une ligne de sortie de latexmk.
pub fn latexmk_phase(line: &str) -> Option<(CompilePhase, Option<u32>)> {
    let c = latexmk_phase_re().captures(line)?;
    let n: Option<u32> = c[1].parse().ok();
    let rule = c[2].to_ascii_lowercase();
    let phase = if rule.contains("biber") {
        CompilePhase::Biber
    } else if rule.contains("bibtex") {
        CompilePhase::Bibtex
    } else if rule.contains("makeindex") {
        CompilePhase::Makeindex
    } else {
        CompilePhase::Latex
    };
    Some((
        phase,
        if phase == CompilePhase::Latex {
            n
        } else {
            None
        },
    ))
}

/// Lance un processus, transmet sa sortie, gère blocage et annulation (CMP-07, CMP-11).
pub async fn exec(
    cmd: &Cmd,
    cwd: &Path,
    bin_dir: Option<&Path>,
    sink: &Arc<dyn JobSink>,
    cancel: &CancellationToken,
    stall: Duration,
    track_latexmk: bool,
) -> ExecResult {
    let (env, env_remove) = crate::proc::spawn::tex_env(bin_dir);
    let spec = crate::proc::spawn::SpawnSpec {
        program: cmd.program.clone(),
        args: cmd.args.clone(),
        cwd: cwd.to_path_buf(),
        env,
        env_remove,
        stdin_null: true,
    };
    let mut child = match crate::proc::spawn::spawn(&spec) {
        Ok(c) => c,
        Err(e) => {
            let name = cmd
                .program
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let msg = match e.kind() {
                std::io::ErrorKind::NotFound => {
                    format!("{name} introuvable : vérifiez la distribution TeX (Réglages > TeX).")
                }
                std::io::ErrorKind::PermissionDenied => {
                    format!("{name} : exécution refusée (droits ou antivirus).")
                }
                _ => format!("Lancement de {name} impossible : {e}"),
            };
            return ExecResult {
                status: ExecStatus::SpawnError,
                exit_code: None,
                output: String::new(),
                error: Some(msg),
            };
        }
    };
    let (tx, mut rx) = mpsc::channel::<(OutputStream, Vec<u8>)>(64);
    for (stream, reader) in [
        (
            OutputStream::Stdout,
            child
                .stdout()
                .take()
                .map(|r| Box::new(r) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
        ),
        (
            OutputStream::Stderr,
            child
                .stderr()
                .take()
                .map(|r| Box::new(r) as Box<dyn tokio::io::AsyncRead + Unpin + Send>),
        ),
    ] {
        if let Some(mut r) = reader {
            let tx = tx.clone();
            tokio::spawn(async move {
                let mut buf = vec![0u8; 16 * 1024];
                loop {
                    match r.read(&mut buf).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if tx.send((stream, buf[..n].to_vec())).await.is_err() {
                                break;
                            }
                        }
                    }
                }
            });
        }
    }
    drop(tx);
    let mut timer = StallTimer::new(stall);
    let mut output = String::new();
    let mut partial: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
    let mut line_buf: [String; 2] = [String::new(), String::new()];
    let mut installing: Option<String> = None;
    let mut handle = |stream: OutputStream,
                      bytes: Vec<u8>,
                      timer: &mut StallTimer,
                      output: &mut String,
                      installing: &mut Option<String>| {
        let idx = if stream == OutputStream::Stdout { 0 } else { 1 };
        let mut data = std::mem::take(&mut partial[idx]);
        data.extend_from_slice(&bytes);
        // Garde les octets UTF-8 incomplets pour le bloc suivant.
        let valid_up_to = match std::str::from_utf8(&data) {
            Ok(_) => data.len(),
            Err(e) if e.error_len().is_none() => e.valid_up_to(),
            Err(_) => data.len(),
        };
        let rest = data.split_off(valid_up_to);
        partial[idx] = rest;
        let text = String::from_utf8_lossy(&data).into_owned();
        if text.is_empty() {
            return;
        }
        timer.touch();
        sink.output(stream, &text);
        if output.len() < CONSOLE_MAX {
            output.push_str(&text);
        }
        line_buf[idx].push_str(&text);
        while let Some(pos) = line_buf[idx].find('\n') {
            let line: String = line_buf[idx][..pos].trim_end_matches('\r').to_string();
            line_buf[idx].drain(..=pos);
            if let Some(pkg) = texlog::miktex_installing_package(&line) {
                sink.package(&pkg, PackageInstallState::Installing);
                timer.set_installing(true);
                *installing = Some(pkg);
            } else if let Some(c) = installed_re().captures(line.trim())
                && installing.as_deref() == Some(&c[1])
            {
                sink.package(&c[1], PackageInstallState::Installed);
                timer.set_installing(false);
                *installing = None;
            } else if installing.is_some()
                && (line.contains("could not be installed") || line.contains("installation failed"))
            {
                sink.package(
                    installing.as_deref().unwrap_or(""),
                    PackageInstallState::Failed,
                );
                timer.set_installing(false);
                *installing = None;
            }
            if track_latexmk && let Some((ph, pass)) = latexmk_phase(&line) {
                sink.phase(ph, pass);
            }
            if !line.trim().is_empty() {
                sink.line(stream, &line);
            }
        }
    };
    // Lecture des sorties jusqu'à fermeture des deux tubes.
    loop {
        tokio::select! {
            m = rx.recv() => match m {
                Some((s, b)) => handle(s, b, &mut timer, &mut output, &mut installing),
                None => break,
            },
            _ = cancel.cancelled() => {
                let _ = Box::into_pin(child.kill()).await;
                return ExecResult { status: ExecStatus::Cancelled, exit_code: None, output, error: None };
            }
            _ = tokio::time::sleep_until(timer.deadline()) => {
                let _ = Box::into_pin(child.kill()).await;
                return ExecResult { status: ExecStatus::Stalled, exit_code: None, output, error: None };
            }
        }
    }
    // Attente de la fin du processus (les tubes peuvent se fermer avant).
    enum W {
        Done(std::io::Result<std::process::ExitStatus>),
        Cancel,
        Stall,
    }
    let w = {
        let wait = child.wait();
        tokio::select! {
            r = wait => W::Done(r),
            _ = cancel.cancelled() => W::Cancel,
            _ = tokio::time::sleep_until(timer.deadline()) => W::Stall,
        }
    };
    match w {
        W::Done(Ok(st)) => ExecResult {
            status: ExecStatus::Exited,
            exit_code: st.code(),
            output,
            error: None,
        },
        W::Done(Err(e)) => ExecResult {
            status: ExecStatus::Exited,
            exit_code: None,
            output,
            error: Some(e.to_string()),
        },
        W::Cancel => {
            let _ = Box::into_pin(child.kill()).await;
            ExecResult {
                status: ExecStatus::Cancelled,
                exit_code: None,
                output,
                error: None,
            }
        }
        W::Stall => {
            let _ = Box::into_pin(child.kill()).await;
            ExecResult {
                status: ExecStatus::Stalled,
                exit_code: None,
                output,
                error: None,
            }
        }
    }
}

/// Extensions supprimées par le nettoyage interne (le PDF et le `.synctex.gz` sont conservés).
pub const CLEAN_EXTS: &[&str] = &[
    "aux",
    "log",
    "out",
    "toc",
    "lof",
    "lot",
    "bbl",
    "blg",
    "bcf",
    "run.xml",
    "fls",
    "fdb_latexmk",
    "idx",
    "ind",
    "ilg",
    "nav",
    "snm",
    "vrb",
    "xdv",
    "glo",
    "gls",
    "glg",
    "ist",
];

/// Exécuteur réel.
pub struct RealRunner;

impl RealRunner {
    fn outcome(r: ExecResult, cmd_line: String) -> RunOutcome {
        let up_to_date = r.output.contains("are up-to-date");
        RunOutcome {
            status: r.status,
            exit_code: r.exit_code,
            command_line: cmd_line,
            console: r.output,
            message: r.error,
            up_to_date,
        }
    }

    async fn run_clean(
        spec: &JobSpec,
        sink: &Arc<dyn JobSink>,
        cancel: &CancellationToken,
    ) -> RunOutcome {
        if recipes::is_latexmk(spec.recipe) {
            let c = recipes::latexmk_clean(&spec.params());
            let line = c.preview();
            sink.phase(CompilePhase::Finishing, None);
            let r = exec(
                &c,
                &spec.root_dir,
                spec.bin_dir().as_deref(),
                sink,
                cancel,
                spec.stall_timeout,
                false,
            )
            .await;
            return Self::outcome(r, line);
        }
        let mut removed = 0;
        for ext in CLEAN_EXTS {
            let p = spec.out_file(ext);
            if p.is_file() && std::fs::remove_file(&p).is_ok() {
                removed += 1;
            }
        }
        RunOutcome {
            status: ExecStatus::Exited,
            exit_code: Some(0),
            command_line: format!("nettoyage de {}", spec.out_dir),
            console: String::new(),
            message: Some(format!("{removed} fichiers auxiliaires supprimés.")),
            up_to_date: false,
        }
    }

    pub fn wants_biber(spec: &JobSpec) -> bool {
        match spec.bib_program {
            Some(texmeta::BibProgram::Biber) => true,
            Some(texmeta::BibProgram::Bibtex) => false,
            None => spec.out_file("bcf").is_file(),
        }
    }

    async fn run_bib(
        spec: &JobSpec,
        sink: &Arc<dyn JobSink>,
        cancel: &CancellationToken,
    ) -> RunOutcome {
        let biber = Self::wants_biber(spec);
        let c = recipes::bib_command(&spec.tex, biber, &spec.out_dir, &spec.stem());
        sink.phase(
            if biber {
                CompilePhase::Biber
            } else {
                CompilePhase::Bibtex
            },
            None,
        );
        let line = c.preview();
        let r = exec(
            &c,
            &spec.root_dir,
            spec.bin_dir().as_deref(),
            sink,
            cancel,
            spec.stall_timeout,
            false,
        )
        .await;
        Self::outcome(r, line)
    }
}

impl Runner for RealRunner {
    fn command_line(&self, spec: &JobSpec) -> String {
        match spec.kind {
            CompileKind::Build => recipes::main_command(&spec.params()).preview(),
            CompileKind::Clean if recipes::is_latexmk(spec.recipe) => {
                recipes::latexmk_clean(&spec.params()).preview()
            }
            CompileKind::Clean => format!("nettoyage de {}", spec.out_dir),
            CompileKind::Bibliography => recipes::bib_command(
                &spec.tex,
                Self::wants_biber(spec),
                &spec.out_dir,
                &spec.stem(),
            )
            .preview(),
        }
    }

    fn run<'a>(
        &'a self,
        spec: &'a JobSpec,
        sink: Arc<dyn JobSink>,
        cancel: CancellationToken,
    ) -> BoxFut<'a, RunOutcome> {
        Box::pin(async move {
            for d in &spec.include_dirs {
                let _ = std::fs::create_dir_all(spec.out_abs().join(d));
            }
            if let Err(e) = std::fs::create_dir_all(spec.out_abs()) {
                return RunOutcome {
                    status: ExecStatus::SpawnError,
                    exit_code: None,
                    command_line: String::new(),
                    console: String::new(),
                    message: Some(format!(
                        "Création du dossier de sortie {} impossible : {e}",
                        spec.out_dir
                    )),
                    up_to_date: false,
                };
            }
            match spec.kind {
                CompileKind::Clean => Self::run_clean(spec, &sink, &cancel).await,
                CompileKind::Bibliography => Self::run_bib(spec, &sink, &cancel).await,
                CompileKind::Build if recipes::is_direct(spec.recipe) => {
                    super::direct::run_direct(spec, &sink, &cancel).await
                }
                CompileKind::Build => {
                    let c = recipes::main_command(&spec.params());
                    let line = c.preview();
                    let latexmk = recipes::is_latexmk(spec.recipe);
                    sink.phase(
                        if latexmk {
                            CompilePhase::Latex
                        } else {
                            CompilePhase::Tectonic
                        },
                        if latexmk { Some(1) } else { None },
                    );
                    let r = exec(
                        &c,
                        &spec.root_dir,
                        spec.bin_dir().as_deref(),
                        &sink,
                        &cancel,
                        spec.stall_timeout,
                        latexmk,
                    )
                    .await;
                    Self::outcome(r, line)
                }
            }
        })
    }
}

/// Arguments sous forme de chaînes (tests).
pub fn os(v: &[&str]) -> Vec<OsString> {
    v.iter().map(OsString::from).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;

    #[derive(Default)]
    struct Rec {
        out: Mutex<String>,
        pkgs: Mutex<Vec<(String, PackageInstallState)>>,
        phases: Mutex<Vec<(CompilePhase, Option<u32>)>>,
    }
    impl JobSink for Rec {
        fn phase(&self, p: CompilePhase, n: Option<u32>) {
            self.phases.lock().push((p, n));
        }
        fn line(&self, _: OutputStream, _: &str) {}
        fn output(&self, _: OutputStream, c: &str) {
            self.out.lock().push_str(c);
        }
        fn package(&self, p: &str, s: PackageInstallState) {
            self.pkgs.lock().push((p.into(), s));
        }
    }

    #[test]
    fn phases() {
        assert_eq!(
            latexmk_phase("Run number 2 of rule 'pdflatex'"),
            Some((CompilePhase::Latex, Some(2)))
        );
        assert_eq!(
            latexmk_phase("Run number 1 of rule 'biber main'"),
            Some((CompilePhase::Biber, None))
        );
        assert_eq!(latexmk_phase("Latexmk: applying rule"), None);
    }

    #[cfg(unix)]
    fn sh(script: &str) -> Cmd {
        Cmd {
            program: "/bin/sh".into(),
            args: os(&["-c", script]),
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn exec_streams_and_detects_install() {
        let rec = Arc::new(Rec::default());
        let sink: Arc<dyn JobSink> = rec.clone();
        let c = sh(
            "echo 'Run number 1 of rule '\\''pdflatex'\\'''; echo 'Installing package siunitx...'; echo 'siunitx installed.'; printf 'é€'; echo; exit 3",
        );
        let r = exec(
            &c,
            &std::env::temp_dir(),
            None,
            &sink,
            &CancellationToken::new(),
            Duration::from_secs(10),
            true,
        )
        .await;
        assert_eq!((r.status, r.exit_code), (ExecStatus::Exited, Some(3)));
        assert!(rec.out.lock().contains("é€"));
        assert_eq!(
            *rec.pkgs.lock(),
            vec![
                ("siunitx".into(), PackageInstallState::Installing),
                ("siunitx".into(), PackageInstallState::Installed)
            ]
        );
        assert_eq!(rec.phases.lock()[0], (CompilePhase::Latex, Some(1)));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn exec_stall_and_cancel() {
        let sink: Arc<dyn JobSink> = Arc::new(Rec::default());
        let t = std::time::Instant::now();
        let r = exec(
            &sh("echo debut; sleep 20"),
            &std::env::temp_dir(),
            None,
            &sink,
            &CancellationToken::new(),
            Duration::from_millis(300),
            false,
        )
        .await;
        assert_eq!(r.status, ExecStatus::Stalled);
        assert!(t.elapsed() < Duration::from_secs(3));
        let tok = CancellationToken::new();
        let t2 = tok.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            t2.cancel();
        });
        let t = std::time::Instant::now();
        let r = exec(
            &sh("sleep 20 & sleep 20"),
            &std::env::temp_dir(),
            None,
            &sink,
            &tok,
            Duration::from_secs(30),
            false,
        )
        .await;
        assert_eq!(r.status, ExecStatus::Cancelled);
        assert!(
            t.elapsed() < Duration::from_millis(800),
            "annulation en {:?}",
            t.elapsed()
        );
        // stdin fermé : `read` échoue immédiatement au lieu de bloquer.
        let r = exec(
            &sh("read x; echo \"lu:$?\""),
            &std::env::temp_dir(),
            None,
            &sink,
            &CancellationToken::new(),
            Duration::from_secs(5),
            false,
        )
        .await;
        assert!(r.output.contains("lu:1"));
    }

    #[tokio::test]
    async fn exec_spawn_error() {
        let sink: Arc<dyn JobSink> = Arc::new(Rec::default());
        let c = Cmd {
            program: "/nonexistent/pdflatex".into(),
            args: vec![],
        };
        let r = exec(
            &c,
            &std::env::temp_dir(),
            None,
            &sink,
            &CancellationToken::new(),
            Duration::from_secs(5),
            false,
        )
        .await;
        assert_eq!(r.status, ExecStatus::SpawnError);
        assert!(r.error.unwrap().contains("pdflatex"));
    }
}
