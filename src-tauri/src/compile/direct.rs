// SPDX-License-Identifier: GPL-3.0-or-later
//! Orchestrateur interne sans Perl (CMP-12) : passes du moteur, bibliographie
//! entre les passes 1 et 2, makeindex, relances sur `Rerun` ou `.aux` modifié,
//! 4 passes au plus.

use std::path::Path;
use std::sync::Arc;

use tokio_util::sync::CancellationToken;

use super::recipes;
use super::runner::{ExecStatus, JobSink, JobSpec, RunOutcome, exec};
use crate::ipc::types::*;

pub const MAX_PASSES: u32 = 4;

fn file_hash(p: &Path) -> Option<u64> {
    std::fs::read(p)
        .ok()
        .map(|b| xxhash_rust::xxh3::xxh3_64(&b))
}

fn mtime(p: &Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).ok()?.modified().ok()
}

/// Faut-il lancer biber/bibtex après la passe 1 ?
/// Bibliographie déclarée, et (`.bcf` ou `.aux` avec `\bibdata`), et `.bbl`
/// absent ou plus ancien qu'un `.bib` (ou que le `.bcf`/`.aux` qui vient de changer).
pub fn needs_bib(spec: &JobSpec, aux_changed: bool) -> Option<bool> {
    if !spec.has_bibliography {
        return None;
    }
    let bcf = spec.out_file("bcf");
    let aux = spec.out_file("aux");
    let biber = match spec.bib_program {
        Some(texmeta::BibProgram::Biber) => true,
        Some(texmeta::BibProgram::Bibtex) => false,
        None => bcf.is_file(),
    };
    let has_input = if biber {
        bcf.is_file()
    } else {
        std::fs::read_to_string(&aux)
            .map(|s| s.contains("\\bibdata"))
            .unwrap_or(false)
    };
    if !has_input {
        return None;
    }
    let bbl = spec.out_file("bbl");
    let bbl_time = mtime(&bbl);
    let stale = match bbl_time {
        None => true,
        Some(t) => {
            spec.bib_files
                .iter()
                .any(|b| mtime(b).is_some_and(|bt| bt > t))
                || (aux_changed && !biber)
        }
    };
    stale.then_some(biber)
}

/// Faut-il une nouvelle passe ?
pub fn needs_rerun(
    log: &texlog::ParsedLog,
    aux_before: Option<u64>,
    aux_after: Option<u64>,
) -> bool {
    log.rerun_needed
        || (aux_before.is_some() && aux_before != aux_after)
        || (aux_before.is_none()
            && aux_after.is_some()
            && log
                .entries
                .iter()
                .any(|e| e.code == texlog::DiagnosticCode::UndefinedReference))
}

fn read_log(p: &Path) -> texlog::ParsedLog {
    match std::fs::read(p) {
        // UTF-8 strict, repli Windows-1252 par ligne (M-4).
        Ok(b) => texlog::parse_log(
            &crate::files::textfile::decode_tool_output(&b),
            &texlog::LogContext::tex(),
        ),
        Err(_) => texlog::ParsedLog::default(),
    }
}

pub async fn run_direct(
    spec: &JobSpec,
    sink: &Arc<dyn JobSink>,
    cancel: &CancellationToken,
) -> RunOutcome {
    let engine_cmd = recipes::main_command(&spec.params());
    let command_line = engine_cmd.preview();
    let bin = spec.bin_dir();
    let mut console = String::new();
    let aux = spec.out_file("aux");
    let log_path = spec.out_file("log");
    let mut bib_done = false;
    let mut last_exit: Option<i32> = None;
    let mut pass = 0;
    while pass < MAX_PASSES {
        pass += 1;
        sink.phase(CompilePhase::Latex, Some(pass));
        let aux_before = file_hash(&aux);
        let r = exec(
            &engine_cmd,
            &spec.root_dir,
            bin.as_deref(),
            sink,
            cancel,
            spec.stall_timeout,
            false,
        )
        .await;
        console.push_str(&r.output);
        if r.status != ExecStatus::Exited {
            return RunOutcome {
                status: r.status,
                exit_code: r.exit_code,
                command_line,
                console,
                message: r.error,
                up_to_date: false,
            };
        }
        last_exit = r.exit_code;
        let log = read_log(&log_path);
        if log.fatal {
            break;
        }
        let aux_after = file_hash(&aux);
        let aux_changed = aux_before != aux_after;
        let mut rerun = pass < MAX_PASSES && needs_rerun(&log, aux_before, aux_after);
        // Bibliographie entre la passe 1 et la passe 2.
        if pass == 1
            && !bib_done
            && let Some(biber) = needs_bib(spec, aux_changed)
        {
            bib_done = true;
            let c = recipes::bib_command(&spec.tex, biber, &spec.out_dir, &spec.stem());
            sink.phase(
                if biber {
                    CompilePhase::Biber
                } else {
                    CompilePhase::Bibtex
                },
                None,
            );
            let br = exec(
                &c,
                &spec.root_dir,
                bin.as_deref(),
                sink,
                cancel,
                spec.stall_timeout,
                false,
            )
            .await;
            console.push_str(&br.output);
            if matches!(br.status, ExecStatus::Cancelled | ExecStatus::Stalled) {
                return RunOutcome {
                    status: br.status,
                    exit_code: br.exit_code,
                    command_line,
                    console,
                    message: br.error,
                    up_to_date: false,
                };
            }
            rerun = true;
        }
        // Index.
        if pass == 1 && spec.out_file("idx").is_file() {
            let c = recipes::makeindex_command(&spec.tex, &spec.out_dir, &spec.stem());
            sink.phase(CompilePhase::Makeindex, None);
            let mr = exec(
                &c,
                &spec.root_dir,
                bin.as_deref(),
                sink,
                cancel,
                spec.stall_timeout,
                false,
            )
            .await;
            console.push_str(&mr.output);
            if matches!(mr.status, ExecStatus::Cancelled | ExecStatus::Stalled) {
                return RunOutcome {
                    status: mr.status,
                    exit_code: mr.exit_code,
                    command_line,
                    console,
                    message: mr.error,
                    up_to_date: false,
                };
            }
            rerun = true;
        }
        if !rerun {
            break;
        }
    }
    RunOutcome {
        status: ExecStatus::Exited,
        exit_code: last_exit,
        command_line,
        console,
        message: None,
        up_to_date: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rerun_rules() {
        let mut l = texlog::ParsedLog::default();
        assert!(!needs_rerun(&l, Some(1), Some(1)));
        assert!(needs_rerun(&l, Some(1), Some(2)));
        l.rerun_needed = true;
        assert!(needs_rerun(&l, Some(1), Some(1)));
    }
}
