// SPDX-License-Identifier: GPL-3.0-or-later
//! Machine à états du service avec un exécuteur simulé (7.3 : CMP-06, 10, 11, 15).

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;

use super::pdf_cache::PdfCache;
use super::runner::*;
use super::service::*;
use crate::ipc::error::IpcError;
use crate::ipc::events::{self, Emitter, RecordingSink};
use crate::ipc::types::*;

/// Ce que l'exécuteur simulé doit faire.
#[derive(Clone)]
enum Behavior {
    /// Écrit le log et le PDF puis sort avec ce code après `ms`.
    Finish {
        ms: u64,
        code: i32,
        write_pdf: bool,
        log: &'static str,
    },
    /// Ne termine jamais (attend l'annulation).
    Hang,
    Stall,
}

struct FakeRunner {
    behavior: Mutex<Behavior>,
    runs: Mutex<Vec<(String, CompileTrigger)>>,
    concurrent: Mutex<(u32, u32)>,
}

impl Runner for FakeRunner {
    fn command_line(&self, spec: &JobSpec) -> String {
        format!("fake {}", spec.root_file)
    }
    fn run<'a>(
        &'a self,
        spec: &'a JobSpec,
        sink: Arc<dyn JobSink>,
        cancel: CancellationToken,
    ) -> BoxFut<'a, RunOutcome> {
        Box::pin(async move {
            self.runs.lock().push((spec.job_id.clone(), spec.trigger));
            {
                let mut c = self.concurrent.lock();
                c.0 += 1;
                c.1 = c.1.max(c.0);
            }
            let b = self.behavior.lock().clone();
            let res = match b {
                Behavior::Finish {
                    ms,
                    code,
                    write_pdf,
                    log,
                } => {
                    sink.output(OutputStream::Stdout, "This is pdfTeX\n");
                    tokio::select! {
                        _ = tokio::time::sleep(Duration::from_millis(ms)) => {
                            std::fs::create_dir_all(spec.out_abs()).unwrap();
                            std::fs::write(spec.out_file("log"), log).unwrap();
                            if write_pdf {
                                std::fs::write(spec.out_file("pdf"), b"%PDF-1.7 fake").unwrap();
                            }
                            RunOutcome { status: ExecStatus::Exited, exit_code: Some(code), command_line: String::new(), console: String::new(), message: None, up_to_date: false }
                        }
                        _ = cancel.cancelled() => RunOutcome { status: ExecStatus::Cancelled, exit_code: None, command_line: String::new(), console: String::new(), message: None, up_to_date: false },
                    }
                }
                Behavior::Hang => {
                    cancel.cancelled().await;
                    RunOutcome {
                        status: ExecStatus::Cancelled,
                        exit_code: None,
                        command_line: String::new(),
                        console: String::new(),
                        message: None,
                        up_to_date: false,
                    }
                }
                Behavior::Stall => RunOutcome {
                    status: ExecStatus::Stalled,
                    exit_code: None,
                    command_line: String::new(),
                    console: String::new(),
                    message: None,
                    up_to_date: false,
                },
            };
            self.concurrent.lock().0 -= 1;
            res
        })
    }
}

struct Provider {
    dir: PathBuf,
    auto: bool,
    quiet: u64,
}

impl SpecProvider for Provider {
    fn spec(
        &self,
        kind: CompileKind,
        trigger: CompileTrigger,
        recipe: Option<RecipeId>,
        _root: Option<&str>,
        job_id: &str,
    ) -> Result<JobSpec, IpcError> {
        Ok(JobSpec {
            job_id: job_id.into(),
            kind,
            trigger,
            recipe: recipe.unwrap_or(RecipeId::DirectPdf),
            root_rel: "main.tex".into(),
            project_dir: self.dir.clone(),
            root_dir: self.dir.clone(),
            root_file: "main.tex".into(),
            out_dir: ".build".into(),
            tex: TexDistribution::none(),
            trusted: true,
            shell_escape: false,
            extra_args: vec![],
            stall_timeout: Duration::from_secs(30),
            miktex_enable_installer: false,
            bib_program: None,
            has_bibliography: false,
            bib_files: vec![],
            include_dirs: vec![],
            copy_pdf_to_root_dir: true,
        })
    }
    fn auto_enabled(&self) -> bool {
        self.auto
    }
    fn quiet_ms(&self) -> u64 {
        self.quiet
    }
}

const ERR_LOG: &str = "(./main.tex\n./main.tex:10: Undefined control sequence.\nl.10 \\foo\n         \n)\nOutput written on main.pdf (1 page, 10 bytes).\n";

fn setup(
    b: Behavior,
    quiet: u64,
) -> (
    tempfile::TempDir,
    Arc<CompileService>,
    Arc<FakeRunner>,
    Arc<RecordingSink>,
) {
    let d = tempfile::tempdir().unwrap();
    let runner = Arc::new(FakeRunner {
        behavior: Mutex::new(b),
        runs: Mutex::new(vec![]),
        concurrent: Mutex::new((0, 0)),
    });
    let rec = RecordingSink::new();
    let svc = CompileService::new(
        tokio::runtime::Handle::current(),
        runner.clone(),
        Emitter(rec.clone()),
        PdfCache::new(),
    );
    svc.set_provider(Some(Arc::new(Provider {
        dir: dunce::canonicalize(d.path()).unwrap(),
        auto: true,
        quiet,
    })));
    (d, svc, runner, rec)
}

fn req(trigger: CompileTrigger) -> CompileStartReq {
    CompileStartReq {
        kind: CompileKind::Build,
        trigger,
        recipe: None,
        root_rel: None,
    }
}

async fn wait_idle(svc: &CompileService) {
    for _ in 0..400 {
        if !svc.is_busy() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    panic!("le service ne s'arrête pas");
}

fn finished(rec: &RecordingSink) -> Vec<CompileResult> {
    rec.of(events::COMPILE_FINISHED)
        .into_iter()
        .map(|v| serde_json::from_value(v).unwrap())
        .collect()
}

#[tokio::test]
async fn queue_of_length_one_most_recent_wins() {
    let (_d, svc, runner, rec) = setup(
        Behavior::Finish {
            ms: 150,
            code: 0,
            write_pdf: true,
            log: "",
        },
        50,
    );
    let a = svc.start(&req(CompileTrigger::Save)).unwrap();
    assert_eq!(a.state, CompileAckState::Started);
    let b = svc.start(&req(CompileTrigger::Save)).unwrap();
    assert_eq!(
        (b.state, b.replaced_job_id.as_deref()),
        (CompileAckState::Queued, None)
    );
    let c = svc.start(&req(CompileTrigger::Idle)).unwrap();
    assert_eq!(
        (c.state, c.replaced_job_id.as_deref()),
        (CompileAckState::Queued, Some(b.job_id.as_str()))
    );
    let st = svc.status();
    assert_eq!(st.running.as_ref().unwrap().job_id, a.job_id);
    assert_eq!(st.queued.unwrap().trigger, CompileTrigger::Idle);
    wait_idle(&svc).await;
    let runs: Vec<String> = runner.runs.lock().iter().map(|r| r.0.clone()).collect();
    assert_eq!(runs, vec![a.job_id.clone(), c.job_id.clone()]);
    assert_eq!(runner.concurrent.lock().1, 1, "jamais deux jobs simultanés");
    let f = finished(&rec);
    assert_eq!(f.len(), 2);
    assert!(
        f.iter()
            .all(|r| r.status == CompileStatusKind::Success && r.pdf.is_some())
    );
    // Deux buildId distincts.
    assert_ne!(
        f[0].pdf.as_ref().unwrap().build_id,
        f[1].pdf.as_ref().unwrap().build_id
    );
    assert_eq!(rec.of(events::COMPILE_STARTED).len(), 2);
}

#[tokio::test]
async fn manual_preempts_running_job() {
    let (_d, svc, runner, rec) = setup(Behavior::Hang, 50);
    let a = svc.start(&req(CompileTrigger::Save)).unwrap();
    tokio::time::sleep(Duration::from_millis(30)).await;
    *runner.behavior.lock() = Behavior::Finish {
        ms: 20,
        code: 0,
        write_pdf: true,
        log: "",
    };
    let b = svc.start(&req(CompileTrigger::Manual)).unwrap();
    assert_eq!(b.state, CompileAckState::Started);
    assert_eq!(b.replaced_job_id.as_deref(), Some(a.job_id.as_str()));
    wait_idle(&svc).await;
    let f = finished(&rec);
    assert_eq!(f[0].status, CompileStatusKind::Cancelled);
    assert_eq!(f[0].job_id, a.job_id);
    assert_eq!(f[1].status, CompileStatusKind::Success);
    assert_eq!(f[1].trigger, CompileTrigger::Manual);
}

#[tokio::test]
async fn cancel_clears_everything() {
    let (_d, svc, _runner, rec) = setup(Behavior::Hang, 50);
    svc.start(&req(CompileTrigger::Save)).unwrap();
    svc.start(&req(CompileTrigger::Save)).unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
    let t = std::time::Instant::now();
    assert!(svc.cancel());
    wait_idle(&svc).await;
    assert!(t.elapsed() < Duration::from_millis(500));
    let f = finished(&rec);
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].status, CompileStatusKind::Cancelled);
    assert!(f[0].pdf.is_none());
    assert!(!svc.cancel());
}

#[tokio::test]
async fn external_burst_gives_one_compile() {
    let (_d, svc, runner, rec) = setup(
        Behavior::Finish {
            ms: 10,
            code: 0,
            write_pdf: true,
            log: "",
        },
        200,
    );
    // 30 écritures sur ~1,5 s : chaque écriture repousse la période de calme.
    let mut ids = std::collections::HashSet::new();
    for _ in 0..30 {
        svc.on_external_change();
        let ack = svc.start(&req(CompileTrigger::External)).unwrap();
        assert_eq!(ack.state, CompileAckState::WaitingQuiet);
        ids.insert(ack.job_id);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(ids.len(), 1, "un seul job en attente de calme");
    assert!(
        runner.runs.lock().is_empty(),
        "rien ne démarre pendant la rafale"
    );
    wait_idle(&svc).await;
    let runs = runner.runs.lock().clone();
    assert_eq!(runs.len(), 1);
    assert_eq!(runs[0].1, CompileTrigger::External);
    assert_eq!(finished(&rec).len(), 1);
}

#[tokio::test]
async fn failure_with_pdf_and_diagnostics() {
    let (d, svc, _runner, rec) = setup(
        Behavior::Finish {
            ms: 10,
            code: 1,
            write_pdf: true,
            log: ERR_LOG,
        },
        50,
    );
    svc.start(&req(CompileTrigger::Manual)).unwrap();
    wait_idle(&svc).await;
    let f = finished(&rec);
    assert_eq!(f[0].status, CompileStatusKind::Failure);
    assert!(
        f[0].pdf.is_some(),
        "PDF affiché malgré les erreurs non fatales (CMP-15)"
    );
    assert_eq!(f[0].counts.errors, 1);
    let dg = &f[0].diagnostics[0];
    assert_eq!(
        (
            dg.file.as_ref().unwrap().rel.as_deref(),
            dg.line,
            dg.command.as_deref()
        ),
        (Some("main.tex"), Some(10), Some("\\foo"))
    );
    // PDF copié à côté de la racine (CMP-13).
    assert!(d.path().join("main.pdf").is_file());
    // Journal brut disponible.
    let log = svc.log_text(None).unwrap();
    assert!(log.text.contains("Undefined control sequence"));
    assert_eq!(
        svc.log_text(Some("inconnu")).unwrap_err().code,
        crate::ipc::error::ErrorCode::NotFound
    );
    let st = svc.status();
    assert!(st.last.is_some() && st.last_success_pdf.is_some() && st.running.is_none());
}

#[tokio::test]
async fn success_requires_fresh_pdf() {
    let (_d, svc, _runner, rec) = setup(
        Behavior::Finish {
            ms: 10,
            code: 0,
            write_pdf: false,
            log: "",
        },
        50,
    );
    svc.start(&req(CompileTrigger::Manual)).unwrap();
    wait_idle(&svc).await;
    let f = finished(&rec);
    assert_eq!(f[0].status, CompileStatusKind::Failure);
    assert!(f[0].pdf.is_none());
}

#[tokio::test]
async fn stalled_message() {
    let (_d, svc, _runner, rec) = setup(Behavior::Stall, 50);
    svc.start(&req(CompileTrigger::Manual)).unwrap();
    wait_idle(&svc).await;
    let f = finished(&rec);
    assert_eq!(f[0].status, CompileStatusKind::Stalled);
    assert!(
        f[0].message
            .as_deref()
            .unwrap()
            .contains("attend une entrée (fichier manquant ?)")
    );
}

#[tokio::test]
async fn no_project() {
    let (_d, svc, _r, _rec) = setup(Behavior::Hang, 50);
    svc.set_provider(None);
    assert_eq!(
        svc.start(&req(CompileTrigger::Manual)).unwrap_err().code,
        crate::ipc::error::ErrorCode::NoProject
    );
}

#[tokio::test]
async fn output_is_batched() {
    let rec = RecordingSink::new();
    let s = ServiceSink::new(Emitter(rec.clone()), "j".into());
    for _ in 0..100 {
        s.output(OutputStream::Stdout, "ligne\n");
    }
    s.output(OutputStream::Stderr, "err\n");
    s.flush();
    let ev = rec.of(events::COMPILE_OUTPUT);
    assert_eq!(ev.len(), 2);
    assert_eq!(ev[0]["chunk"].as_str().unwrap().len(), 600);
    assert_eq!(ev[1]["stream"], "stderr");
}
