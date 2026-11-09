// SPDX-License-Identifier: GPL-3.0-or-later
//! Service de compilation (CMP-06, CMP-07, CMP-10, CMP-11, CMP-13 à CMP-15) :
//! un job actif par projet, file de longueur 1 (la plus récente remplace),
//! préemption par une demande manuelle, période de calme pour les écritures
//! externes, finalisation (journaux, diagnostics, PDF en mémoire).

use std::collections::VecDeque;
use std::path::Path;
use std::sync::{Arc, Weak};
use std::time::Duration;

use parking_lot::Mutex;
use tokio::runtime::Handle;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

use super::diagnostics;
use super::pdf_cache::PdfCache;
use super::runner::{ExecStatus, JobSink, JobSpec, RunOutcome, Runner};
use crate::files::textfile::decode_tool_output;
use crate::ipc::error::IpcError;
use crate::ipc::events::{self, Emitter, Throttle};
use crate::ipc::types::*;

/// Fournit le `JobSpec` d'une demande (projet, réglages, distribution).
pub trait SpecProvider: Send + Sync + 'static {
    fn spec(
        &self,
        kind: CompileKind,
        trigger: CompileTrigger,
        recipe: Option<RecipeId>,
        root_rel: Option<&str>,
        job_id: &str,
    ) -> Result<JobSpec, IpcError>;
    /// Compilation automatique active (`compile.autoMode` vaut `onSave` ou `idle`).
    fn auto_enabled(&self) -> bool;
    /// `compile.externalQuietMs`.
    fn quiet_ms(&self) -> u64;
}

/// Après un job réussi (chargement de l'index SyncTeX, métriques).
pub trait AfterBuild: Send + Sync + 'static {
    fn after_build(&self, spec: &JobSpec, result: &CompileResult);
}

struct Running {
    started: CompileStartedEvent,
    cancel: CancellationToken,
}

struct Quiet {
    job_id: String,
    deadline: Instant,
    generation: u64,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    queued: Option<JobSpec>,
    quiet: Option<Quiet>,
    quiet_gen: u64,
    last: Option<CompileResult>,
    last_success_pdf: Option<PdfDocumentRef>,
    /// (job_id, texte brut du journal, tronqué)
    logs: VecDeque<(String, String, bool)>,
    count: u64,
    last_duration_ms: Option<u64>,
    /// Incrémenté à la fermeture du projet : les jobs d'avant sont ignorés.
    epoch: u64,
}

pub struct CompileService {
    me: Weak<CompileService>,
    rt: Handle,
    runner: Arc<dyn Runner>,
    emitter: Emitter,
    pub pdf: Arc<PdfCache>,
    provider: Mutex<Option<Arc<dyn SpecProvider>>>,
    after: Mutex<Option<Arc<dyn AfterBuild>>>,
    st: Mutex<State>,
}

pub const LOG_MAX: usize = 8 * 1024 * 1024;

impl CompileService {
    pub fn new(
        rt: Handle,
        runner: Arc<dyn Runner>,
        emitter: Emitter,
        pdf: Arc<PdfCache>,
    ) -> Arc<Self> {
        Arc::new_cyclic(|me| Self {
            me: me.clone(),
            rt,
            runner,
            emitter,
            pdf,
            provider: Mutex::new(None),
            after: Mutex::new(None),
            st: Mutex::new(State::default()),
        })
    }

    pub fn set_provider(&self, p: Option<Arc<dyn SpecProvider>>) {
        *self.provider.lock() = p;
    }
    pub fn set_after_build(&self, a: Option<Arc<dyn AfterBuild>>) {
        *self.after.lock() = a;
    }

    fn provider(&self) -> Result<Arc<dyn SpecProvider>, IpcError> {
        self.provider
            .lock()
            .clone()
            .ok_or_else(IpcError::no_project)
    }

    /// `compile_start` : ne bloque jamais.
    pub fn start(&self, req: &CompileStartReq) -> Result<CompileAck, IpcError> {
        let provider = self.provider()?;
        let job_id = uuid::Uuid::new_v4().to_string();
        // Validation synchrone (racine, recette disponible).
        let spec = provider.spec(
            req.kind,
            req.trigger,
            req.recipe,
            req.root_rel.as_deref(),
            &job_id,
        )?;
        if req.trigger == CompileTrigger::External && req.kind == CompileKind::Build {
            return Ok(self.schedule_quiet(provider.quiet_ms()));
        }
        Ok(self.submit(spec))
    }

    fn submit(&self, spec: JobSpec) -> CompileAck {
        let job_id = spec.job_id.clone();
        let mut st = self.st.lock();
        match &st.running {
            None => {
                let replaced = st.queued.take().map(|q| q.job_id);
                self.launch(&mut st, spec);
                CompileAck {
                    job_id,
                    state: CompileAckState::Started,
                    replaced_job_id: replaced,
                }
            }
            Some(r) => {
                if spec.trigger.is_manual() && spec.kind != CompileKind::Clean {
                    // F5 pendant un job : annulation puis redémarrage dès que l'arbre est tué.
                    r.cancel.cancel();
                    let replaced = st
                        .queued
                        .take()
                        .map(|q| q.job_id)
                        .or_else(|| st.running.as_ref().map(|r| r.started.job_id.clone()));
                    st.queued = Some(spec);
                    CompileAck {
                        job_id,
                        state: CompileAckState::Started,
                        replaced_job_id: replaced,
                    }
                } else {
                    let replaced = st.queued.replace(spec).map(|q| q.job_id);
                    CompileAck {
                        job_id,
                        state: CompileAckState::Queued,
                        replaced_job_id: replaced,
                    }
                }
            }
        }
    }

    /// Écriture externe d'un fichier compilable (CMP-10) : programme ou repousse
    /// une compilation `external` après la période de calme.
    pub fn on_external_change(&self) {
        let Ok(p) = self.provider() else { return };
        if !p.auto_enabled() {
            return;
        }
        self.schedule_quiet(p.quiet_ms());
    }

    /// Toute activité disque externe du projet repousse la période de calme en cours.
    pub fn on_external_activity(&self) {
        let Ok(p) = self.provider() else { return };
        let mut st = self.st.lock();
        if let Some(q) = st.quiet.as_mut() {
            q.deadline = Instant::now() + Duration::from_millis(p.quiet_ms());
        }
    }

    fn schedule_quiet(&self, quiet_ms: u64) -> CompileAck {
        let mut st = self.st.lock();
        let deadline = Instant::now() + Duration::from_millis(quiet_ms);
        if let Some(q) = st.quiet.as_mut() {
            q.deadline = deadline;
            return CompileAck {
                job_id: q.job_id.clone(),
                state: CompileAckState::WaitingQuiet,
                replaced_job_id: None,
            };
        }
        st.quiet_gen += 1;
        let generation = st.quiet_gen;
        let job_id = uuid::Uuid::new_v4().to_string();
        st.quiet = Some(Quiet {
            job_id: job_id.clone(),
            deadline,
            generation,
        });
        drop(st);
        let me = self.me.clone();
        self.rt.spawn(async move {
            loop {
                let Some(svc) = me.upgrade() else { return };
                let dl = {
                    let st = svc.st.lock();
                    match &st.quiet {
                        Some(q) if q.generation == generation => q.deadline,
                        _ => return,
                    }
                };
                drop(svc);
                if Instant::now() >= dl {
                    break;
                }
                tokio::time::sleep_until(dl).await;
            }
            let Some(svc) = me.upgrade() else { return };
            let job_id = {
                let mut st = svc.st.lock();
                match st.quiet.take() {
                    Some(q) if q.generation == generation => q.job_id,
                    other => {
                        st.quiet = other;
                        return;
                    }
                }
            };
            let Ok(p) = svc.provider() else { return };
            match p.spec(
                CompileKind::Build,
                CompileTrigger::External,
                None,
                None,
                &job_id,
            ) {
                Ok(spec) => {
                    svc.submit(spec);
                }
                Err(e) => tracing::warn!("compilation externe impossible : {}", e.message),
            }
        });
        CompileAck {
            job_id,
            state: CompileAckState::WaitingQuiet,
            replaced_job_id: None,
        }
    }

    /// `compile_cancel` : annule le job courant, vide la file et la période de calme.
    pub fn cancel(&self) -> bool {
        let mut st = self.st.lock();
        let mut any = st.queued.take().is_some();
        any |= st.quiet.take().is_some();
        if let Some(r) = &st.running {
            r.cancel.cancel();
            any = true;
        }
        any
    }

    /// Fermeture du projet : tout est arrêté et oublié.
    pub fn reset(&self) {
        self.cancel();
        let mut st = self.st.lock();
        st.epoch += 1;
        st.last = None;
        st.last_success_pdf = None;
        st.logs.clear();
        drop(st);
        self.pdf.clear();
    }

    pub fn status(&self) -> CompileStatus {
        let st = self.st.lock();
        CompileStatus {
            running: st.running.as_ref().map(|r| r.started.clone()),
            queued: st.queued.as_ref().map(|q| QueuedCompile {
                kind: q.kind,
                trigger: q.trigger,
            }),
            last: st.last.clone(),
            last_success_pdf: st.last_success_pdf.clone(),
        }
    }

    pub fn is_busy(&self) -> bool {
        let st = self.st.lock();
        st.running.is_some() || st.queued.is_some() || st.quiet.is_some()
    }

    pub fn metrics(&self) -> (Option<u64>, u64) {
        let st = self.st.lock();
        (st.last_duration_ms, st.count)
    }

    pub fn set_last_success_pdf(&self, pdf: PdfDocumentRef) {
        self.st.lock().last_success_pdf = Some(pdf);
    }

    pub fn log_text(&self, job_id: Option<&str>) -> Result<LogText, IpcError> {
        let st = self.st.lock();
        let found = match job_id {
            Some(id) => st.logs.iter().find(|(j, _, _)| j == id),
            None => st.logs.back(),
        };
        match found {
            Some((j, t, tr)) => Ok(LogText {
                job_id: j.clone(),
                text: t.clone(),
                truncated: *tr,
            }),
            None => Err(IpcError::not_found("Journal de compilation")),
        }
    }

    fn launch(&self, st: &mut State, spec: JobSpec) {
        let cancel = CancellationToken::new();
        let started = CompileStartedEvent {
            job_id: spec.job_id.clone(),
            kind: spec.kind,
            trigger: spec.trigger,
            recipe: spec.recipe,
            root_rel: spec.root_rel.clone(),
            command_line: self.runner.command_line(&spec),
            started_at_ms: now_ms(),
        };
        st.running = Some(Running {
            started: started.clone(),
            cancel: cancel.clone(),
        });
        let epoch = st.epoch;
        let me = self.me.clone();
        self.rt.spawn(async move {
            let Some(svc) = me.upgrade() else { return };
            svc.run_job(spec, started, cancel, epoch).await;
        });
    }

    async fn run_job(
        self: Arc<Self>,
        spec: JobSpec,
        started: CompileStartedEvent,
        cancel: CancellationToken,
        epoch: u64,
    ) {
        self.emitter.emit(events::COMPILE_STARTED, &started);
        let t0 = std::time::Instant::now();
        let start_time = std::time::SystemTime::now();
        let sink = Arc::new(ServiceSink::new(self.emitter.clone(), spec.job_id.clone()));
        let flusher = {
            let s = sink.clone();
            let c = cancel.clone();
            let done = CancellationToken::new();
            let d2 = done.clone();
            self.rt.spawn(async move {
                let mut iv = tokio::time::interval(Duration::from_millis(100));
                loop {
                    tokio::select! {
                        _ = iv.tick() => s.flush(),
                        _ = d2.cancelled() => break,
                    }
                }
                let _ = c;
            });
            done
        };
        sink.phase(CompilePhase::Starting, None);
        let outcome = self
            .runner
            .run(&spec, sink.clone() as Arc<dyn JobSink>, cancel.clone())
            .await;
        flusher.cancel();
        sink.flush();
        sink.phase(CompilePhase::Finishing, None);
        let duration = t0.elapsed().as_millis() as u64;
        let (result, log) = self.finalize(&spec, &outcome, start_time, duration);
        // Index SyncTeX avant l'émission de `compile://finished` si le chargement est rapide (3.5, point 6).
        let after = self.after.lock().clone();
        if result.pdf.is_some()
            && let Some(a) = after
        {
            let s2 = spec.clone();
            let r2 = result.clone();
            let h = tokio::task::spawn_blocking(move || a.after_build(&s2, &r2));
            let _ = tokio::time::timeout(Duration::from_millis(150), h).await;
        }
        let next = {
            let mut st = self.st.lock();
            if st.epoch == epoch {
                st.count += 1;
                st.last_duration_ms = Some(duration);
                st.logs.push_back((spec.job_id.clone(), log.0, log.1));
                while st.logs.len() > 3 {
                    st.logs.pop_front();
                }
                if let Some(p) = &result.pdf {
                    st.last_success_pdf = Some(p.clone());
                }
                st.last = Some(result.clone());
            }
            st.running = None;
            let next = st.queued.take();
            if let Some(n) = next {
                self.launch(&mut st, n);
                true
            } else {
                false
            }
        };
        let _ = next;
        if self.st.lock().epoch == epoch {
            self.emitter.emit(events::COMPILE_FINISHED, &result);
        }
    }

    fn finalize(
        &self,
        spec: &JobSpec,
        out: &RunOutcome,
        start: std::time::SystemTime,
        duration_ms: u64,
    ) -> (CompileResult, (String, bool)) {
        let fresh = |p: &Path| {
            std::fs::metadata(p)
                .ok()
                .and_then(|m| m.modified().ok())
                .is_some_and(|t| t + Duration::from_secs(1) >= start)
        };
        let log_path = spec.out_file("log");
        let mut parsed: Vec<texlog::ParsedLog> = Vec::new();
        let mut raw_log = String::new();
        let mut truncated = false;
        if fresh(&log_path)
            && let Ok(bytes) = std::fs::read(&log_path)
        {
            // UTF-8 strict, repli Windows-1252 par ligne (M-4).
            let text = decode_tool_output(&bytes);
            parsed.push(texlog::parse_log(&text, &texlog::LogContext::tex()));
            if text.len() > LOG_MAX {
                let mut cut = text.len() - LOG_MAX;
                while !text.is_char_boundary(cut) {
                    cut += 1;
                }
                raw_log = text[cut..].to_string();
                truncated = true;
            } else {
                raw_log = text.into_owned();
            }
        }
        if raw_log.is_empty() {
            raw_log = out.console.clone();
        }
        if super::recipes::is_latexmk(spec.recipe) {
            parsed.push(texlog::parse_log(
                &out.console,
                &texlog::LogContext::of(texlog::LogKind::LatexmkOutput),
            ));
        } else if spec.recipe == RecipeId::Tectonic {
            parsed.push(texlog::parse_log(
                &out.console,
                &texlog::LogContext::of(texlog::LogKind::TectonicOutput),
            ));
        }
        let blg = spec.out_file("blg");
        if fresh(&blg)
            && let Ok(b) = std::fs::read(&blg)
        {
            let t = decode_tool_output(&b);
            let kind = if t.contains("> INFO - This is Biber") || t.contains("Biber.pm") {
                texlog::LogKind::BiberBlg
            } else {
                texlog::LogKind::BibtexBlg
            };
            parsed.push(texlog::parse_log(&t, &texlog::LogContext::of(kind)));
        }
        let ilg = spec.out_file("ilg");
        if fresh(&ilg)
            && let Ok(b) = std::fs::read(&ilg)
        {
            parsed.push(texlog::parse_log(
                &decode_tool_output(&b),
                &texlog::LogContext::of(texlog::LogKind::MakeindexIlg),
            ));
        }
        let merged = texlog::merge(parsed);
        let diags = diagnostics::convert(
            merged.entries,
            &spec.project_dir,
            &spec.root_dir,
            &spec.out_abs(),
            &spec.root_rel,
        );
        let counts = diagnostics::counts(&diags);
        let pdf_path = spec.out_file("pdf");
        let pdf_fresh = fresh(&pdf_path) || (out.up_to_date && pdf_path.is_file());
        let mut message = out.message.clone();
        let tool = spec.tex.tools.get(&match spec.recipe {
            r if super::recipes::is_latexmk(r) => TexTool::Latexmk,
            RecipeId::Tectonic => TexTool::Tectonic,
            r => super::recipes::engine_tool(
                super::recipes::family(r).unwrap_or(super::recipes::Family::Pdf),
            ),
        });
        let tool_name = tool
            .and_then(|p| {
                Path::new(p)
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| "latexmk".into());
        let status = match out.status {
            ExecStatus::Cancelled => CompileStatusKind::Cancelled,
            ExecStatus::SpawnError => CompileStatusKind::SpawnError,
            ExecStatus::Stalled => {
                message = Some(format!(
                    "{tool_name} attend une entrée (fichier manquant ?). Compilation arrêtée après {} s sans sortie.",
                    spec.stall_timeout.as_secs()
                ));
                CompileStatusKind::Stalled
            }
            ExecStatus::Exited => {
                let ok = out.exit_code == Some(0);
                match spec.kind {
                    CompileKind::Build if ok && pdf_fresh => CompileStatusKind::Success,
                    CompileKind::Build => CompileStatusKind::Failure,
                    _ if ok => CompileStatusKind::Success,
                    _ => CompileStatusKind::Failure,
                }
            }
        };
        let mut pdf = None;
        if spec.kind == CompileKind::Build
            && matches!(
                status,
                CompileStatusKind::Success | CompileStatusKind::Failure
            )
            && pdf_fresh
        {
            match self.pdf.load(&pdf_path, false) {
                Ok(r) => pdf = Some(r),
                Err(e) => message = Some(format!("PDF produit mais illisible : {e}")),
            }
            if spec.copy_pdf_to_root_dir {
                let dst = spec.root_dir.join(format!("{}.pdf", spec.stem()));
                if dst != pdf_path
                    && let Err(e) = crate::files::atomic::copy_atomic(&pdf_path, &dst)
                {
                    let note = format!(
                        "Copie du PDF à côté de la racine impossible ({}), fichier probablement ouvert dans une autre visionneuse.",
                        crate::ipc::error::io_message(&e)
                    );
                    message = Some(match message {
                        Some(m) => format!("{m} {note}"),
                        None => note,
                    });
                }
            }
        }
        if status == CompileStatusKind::Failure
            && message.is_none()
            && spec.kind == CompileKind::Build
            && counts.errors == 0
        {
            message = Some(match out.exit_code {
                Some(c) => format!("{tool_name} s'est terminé avec le code {c}."),
                None => format!("{tool_name} s'est terminé anormalement."),
            });
        }
        let synctex = pdf.is_some()
            && (fresh(&spec.out_file("synctex.gz")) || fresh(&spec.out_file("synctex")));
        let result = CompileResult {
            job_id: spec.job_id.clone(),
            kind: spec.kind,
            trigger: spec.trigger,
            recipe: spec.recipe,
            root_rel: spec.root_rel.clone(),
            status,
            exit_code: out.exit_code,
            duration_ms,
            finished_at_ms: now_ms(),
            diagnostics: diags,
            counts,
            pdf,
            synctex,
            log_abs: log_path
                .is_file()
                .then(|| crate::files::paths::display_abs(&log_path)),
            message,
        };
        (result, (raw_log, truncated))
    }
}

/// Sink du service : regroupement de la sortie (100 ms, 64 Kio) et limitation de la progression (4/s).
pub struct ServiceSink {
    emitter: Emitter,
    job_id: String,
    started: std::time::Instant,
    buf: Mutex<Vec<(OutputStream, String)>>,
    throttle: Throttle,
    phase: Mutex<(CompilePhase, Option<u32>, Option<String>)>,
}

pub const OUTPUT_BATCH: usize = 64 * 1024;

impl ServiceSink {
    pub fn new(emitter: Emitter, job_id: String) -> Self {
        Self {
            emitter,
            job_id,
            started: std::time::Instant::now(),
            buf: Mutex::new(Vec::new()),
            throttle: Throttle::per_second(4),
            phase: Mutex::new((CompilePhase::Starting, None, None)),
        }
    }

    pub fn flush(&self) {
        let items = std::mem::take(&mut *self.buf.lock());
        // Regroupe par flux consécutifs.
        let mut cur: Option<(OutputStream, String)> = None;
        for (s, c) in items {
            match &mut cur {
                Some((cs, cc)) if *cs == s && cc.len() + c.len() <= OUTPUT_BATCH => cc.push_str(&c),
                _ => {
                    if let Some((cs, cc)) = cur.take() {
                        self.emitter.emit(
                            events::COMPILE_OUTPUT,
                            &CompileOutputEvent {
                                job_id: self.job_id.clone(),
                                stream: cs,
                                chunk: cc,
                            },
                        );
                    }
                    cur = Some((s, c));
                }
            }
        }
        if let Some((cs, cc)) = cur {
            self.emitter.emit(
                events::COMPILE_OUTPUT,
                &CompileOutputEvent {
                    job_id: self.job_id.clone(),
                    stream: cs,
                    chunk: cc,
                },
            );
        }
    }

    fn progress(&self, installing: Option<String>) {
        let p = self.phase.lock().clone();
        self.emitter.emit(
            events::COMPILE_PROGRESS,
            &CompileProgressEvent {
                job_id: self.job_id.clone(),
                phase: p.0,
                pass: p.1,
                elapsed_ms: self.started.elapsed().as_millis() as u64,
                last_line: p.2,
                installing_package: installing,
            },
        );
    }
}

impl JobSink for ServiceSink {
    fn phase(&self, phase: CompilePhase, pass: Option<u32>) {
        {
            let mut p = self.phase.lock();
            if p.0 == phase && p.1 == pass {
                return;
            }
            p.0 = phase;
            p.1 = pass;
        }
        self.progress(None);
    }
    fn line(&self, _stream: OutputStream, line: &str) {
        self.phase.lock().2 = Some(line.chars().take(300).collect());
        if self.throttle.allow("line") {
            self.progress(None);
        }
    }
    fn output(&self, stream: OutputStream, chunk: &str) {
        let total: usize = {
            let mut b = self.buf.lock();
            b.push((stream, chunk.to_string()));
            b.iter().map(|(_, c)| c.len()).sum()
        };
        if total >= OUTPUT_BATCH {
            self.flush();
        }
    }
    fn package(&self, package: &str, state: PackageInstallState) {
        self.emitter.emit(
            events::COMPILE_PACKAGE_INSTALL,
            &PackageInstallEvent {
                job_id: self.job_id.clone(),
                package: package.to_string(),
                state,
            },
        );
        if state == PackageInstallState::Installing {
            self.progress(Some(package.to_string()));
        }
    }
}
