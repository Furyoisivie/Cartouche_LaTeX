// SPDX-License-Identifier: GPL-3.0-or-later
//! Journaux de BibTeX (`.blg`), Biber (`.blg`) et makeindex (`.ilg`) (LOG-05).

use std::sync::OnceLock;

use regex::Regex;

use crate::filestack::normalize_log_path;
use crate::model::*;
use crate::tokenizer::physical_lines;

struct Res {
    bt_line_of_file: Regex,
    bt_db: Regex,
    biber: Regex,
    biber_file_line: Regex,
    biber_tmp: Regex,
    biber_cannot_find: Regex,
    mi_error: Regex,
    mi_warn: Regex,
}

fn res() -> &'static Res {
    static R: OnceLock<Res> = OnceLock::new();
    R.get_or_init(|| Res {
        bt_line_of_file: Regex::new(r"-+line (\d+) of file (.+)$").unwrap(),
        bt_db: Regex::new(r"^I couldn't open (?:database|style|auxiliary) file (.+)$").unwrap(),
        biber: Regex::new(r"^\[\d+\] [^>]*> (INFO|WARN|ERROR) - (.*)$").unwrap(),
        biber_file_line: Regex::new(
            r"^(?:BibTeX subsystem: )?(.+?\.bib)(?:_\d+\.utf8)?, line (\d+), (.*)$",
        )
        .unwrap(),
        biber_tmp: Regex::new(r"(?:[^/\\]*[/\\])*([^/\\]+?\.bib)(?:_\d+\.utf8)?$").unwrap(),
        biber_cannot_find: Regex::new(r"Cannot find (?:file )?'([^']+)'").unwrap(),
        mi_error: Regex::new(r"^!! (.*?) \((?:file|input) = ([^,]+), line = (\d+)\):?").unwrap(),
        mi_warn: Regex::new(r"^## Warning \(input = ([^,]+), line = (\d+);").unwrap(),
    })
}

fn entry(
    severity: Severity,
    code: DiagnosticCode,
    message: String,
    log_line: u32,
    raw: String,
    source: EntrySource,
) -> LogEntry {
    LogEntry {
        severity,
        code,
        file: None,
        line: None,
        end_line: None,
        message,
        detail: None,
        command: None,
        package: None,
        log_line,
        raw,
        source,
    }
}

/// Fichier `.blg` de BibTeX.
pub fn parse_bibtex(text: &str) -> ParsedLog {
    let r = res();
    let lines: Vec<&str> = physical_lines(text).collect();
    let mut out = ParsedLog::default();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i];
        let log_line = (i + 1) as u32;
        if let Some(rest) = line.strip_prefix("Warning--") {
            let mut e = entry(
                Severity::Warning,
                DiagnosticCode::BibWarning,
                rest.trim().to_string(),
                log_line,
                line.to_string(),
                EntrySource::Bibtex,
            );
            if rest.starts_with("I didn't find a database entry") {
                e.code = DiagnosticCode::UndefinedCitation;
            }
            if let Some(next) = lines.get(i + 1)
                && let Some(c) = r.bt_line_of_file.captures(next)
                && next.starts_with("--")
            {
                e.line = c[1].parse().ok();
                e.file = Some(normalize_log_path(&c[2]));
                e.raw.push('\n');
                e.raw.push_str(next);
                i += 1;
            }
            out.entries.push(e);
            i += 1;
            continue;
        }
        if let Some(c) = r.bt_db.captures(line) {
            let name = c[1].trim().to_string();
            let mut e = entry(
                Severity::Error,
                DiagnosticCode::MissingFile,
                line.trim().to_string(),
                log_line,
                line.to_string(),
                EntrySource::Bibtex,
            );
            if let Some(next) = lines.get(i + 1)
                && let Some(c2) = r.bt_line_of_file.captures(next)
            {
                e.line = c2[1].parse().ok();
                e.file = Some(normalize_log_path(&c2[2]));
            }
            if !out.missing_files.contains(&name) {
                out.missing_files.push(name);
            }
            out.entries.push(e);
            i += 1;
            continue;
        }
        // Erreur générique : "<message>---line N of file F" suivie du contexte ` : `.
        if let Some(c) = r.bt_line_of_file.captures(line)
            && !line.starts_with("--")
            && line.contains("---line")
        {
            let msg = line[..line.find("---line").unwrap_or(line.len())]
                .trim()
                .to_string();
            let mut e = entry(
                Severity::Error,
                DiagnosticCode::BibError,
                msg,
                log_line,
                line.to_string(),
                EntrySource::Bibtex,
            );
            e.line = c[1].parse().ok();
            e.file = Some(normalize_log_path(&c[2]));
            let mut ctx = Vec::new();
            let mut j = i + 1;
            while j < lines.len() && lines[j].starts_with(" : ") && ctx.len() < 4 {
                ctx.push(lines[j].trim_end().to_string());
                j += 1;
            }
            if !ctx.is_empty() {
                e.detail = Some(ctx.join("\n"));
            }
            if lines
                .get(j)
                .is_some_and(|l| l.starts_with("(Error may have been on previous line)"))
                && let Some(l) = e.line
            {
                e.end_line = Some(l);
                e.line = Some(l.saturating_sub(1).max(1));
            }
            out.entries.push(e);
            i = j;
            continue;
        }
        // "I found no \bibstyle command---while reading file main.aux"
        if let Some(idx) = line.find("---while reading file ") {
            let msg = line[..idx].trim().to_string();
            let file = line[idx + "---while reading file ".len()..].trim();
            let mut e = entry(
                Severity::Error,
                DiagnosticCode::BibError,
                msg,
                log_line,
                line.to_string(),
                EntrySource::Bibtex,
            );
            e.file = Some(normalize_log_path(file));
            out.entries.push(e);
            i += 1;
            continue;
        }
        if line.starts_with("Aborted at line") || line.starts_with("Sorry---you've exceeded") {
            out.entries.push(entry(
                Severity::Error,
                DiagnosticCode::BibError,
                line.trim().to_string(),
                log_line,
                line.to_string(),
                EntrySource::Bibtex,
            ));
            out.fatal = true;
        }
        i += 1;
    }
    out
}

fn biber_bib_name(path: &str) -> String {
    match res().biber_tmp.captures(path) {
        Some(c) if path.contains("biber_tmp") || path.ends_with(".utf8") => c[1].to_string(),
        _ => normalize_log_path(path),
    }
}

/// Fichier `.blg` de Biber.
pub fn parse_biber(text: &str) -> ParsedLog {
    let r = res();
    let mut out = ParsedLog::default();
    for (idx, line) in physical_lines(text).enumerate() {
        let Some(c) = r.biber.captures(line) else {
            continue;
        };
        let level = &c[1];
        let msg = c[2].trim().to_string();
        if level == "INFO" {
            continue;
        }
        let severity = if level == "ERROR" {
            Severity::Error
        } else {
            Severity::Warning
        };
        let mut code = if level == "ERROR" {
            DiagnosticCode::BibError
        } else {
            DiagnosticCode::BibWarning
        };
        let mut e = entry(
            severity,
            code,
            msg.clone(),
            (idx + 1) as u32,
            line.to_string(),
            EntrySource::Biber,
        );
        if let Some(fc) = r.biber_file_line.captures(&msg) {
            e.file = Some(biber_bib_name(&fc[1]));
            e.line = fc[2].parse().ok();
            e.message = fc[3].trim().to_string();
        }
        if msg.contains("I didn't find a database entry") {
            code = DiagnosticCode::UndefinedCitation;
        } else if let Some(m) = r.biber_cannot_find.captures(&msg) {
            code = DiagnosticCode::MissingFile;
            let name = m[1].to_string();
            if !out.missing_files.contains(&name) {
                out.missing_files.push(name);
            }
        }
        e.code = code;
        out.entries.push(e);
    }
    out
}

/// Fichier `.ilg` de makeindex.
pub fn parse_makeindex(text: &str) -> ParsedLog {
    let r = res();
    let lines: Vec<&str> = physical_lines(text).collect();
    let mut out = ParsedLog::default();
    for (i, line) in lines.iter().enumerate() {
        let next = lines
            .get(i + 1)
            .map(|l| l.trim().trim_start_matches("-- ").to_string());
        if let Some(c) = r.mi_error.captures(line) {
            let mut e = entry(
                Severity::Error,
                DiagnosticCode::Other,
                next.clone().unwrap_or_else(|| c[1].to_string()),
                (i + 1) as u32,
                line.to_string(),
                EntrySource::Makeindex,
            );
            e.file = Some(normalize_log_path(&c[2]));
            e.line = c[3].parse().ok();
            out.entries.push(e);
        } else if let Some(c) = r.mi_warn.captures(line) {
            let mut e = entry(
                Severity::Warning,
                DiagnosticCode::Other,
                next.clone().unwrap_or_else(|| line.to_string()),
                (i + 1) as u32,
                line.to_string(),
                EntrySource::Makeindex,
            );
            e.file = Some(normalize_log_path(&c[1]));
            e.line = c[2].parse().ok();
            out.entries.push(e);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn biber_tmp_name() {
        assert_eq!(
            biber_bib_name("/tmp/biber_tmp_Ab12/refs.bib_4321.utf8"),
            "refs.bib"
        );
        assert_eq!(
            biber_bib_name("C:\\Users\\x\\AppData\\Local\\Temp\\biber_tmp_x\\my refs.bib_1.utf8"),
            "my refs.bib"
        );
        assert_eq!(biber_bib_name("./biblio/refs.bib"), "biblio/refs.bib");
    }
}
