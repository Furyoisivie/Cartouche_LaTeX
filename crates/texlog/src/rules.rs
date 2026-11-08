// SPDX-License-Identifier: GPL-3.0-or-later
//! Règles de reconnaissance des journaux TeX (pdfTeX, XeTeX, LuaTeX), latexmk et Tectonic.

use std::sync::OnceLock;

use regex::Regex;

use crate::filestack::{FileStack, looks_like_path, normalize_log_path};
use crate::model::*;
use crate::tokenizer::{Line, logical_lines};

struct Res {
    file_line: Regex,
    pkg_warning: Regex,
    class_warning: Regex,
    pkg_error: Regex,
    class_error: Regex,
    input_line: Regex,
    badbox: Regex,
    lines_range: Regex,
    detected_line: Regex,
    output_written: Regex,
    quoted: Regex,
    ctx_line: Regex,
    cs: Regex,
    continuation: Regex,
    begin_end: Regex,
    env_undef: Regex,
    tectonic: Regex,
    latexmk_missing: Regex,
}

fn res() -> &'static Res {
    static R: OnceLock<Res> = OnceLock::new();
    R.get_or_init(|| Res {
        file_line: Regex::new(r"^(.+?):(\d+): (.*)$").unwrap(),
        pkg_warning: Regex::new(r"^Package ([^\s]+) Warning: ?(.*)$").unwrap(),
        class_warning: Regex::new(r"^Class ([^\s]+) Warning: ?(.*)$").unwrap(),
        pkg_error: Regex::new(r"^Package ([^\s]+) Error: ?(.*)$").unwrap(),
        class_error: Regex::new(r"^Class ([^\s]+) Error: ?(.*)$").unwrap(),
        input_line: Regex::new(r"on input line (\d+)").unwrap(),
        badbox: Regex::new(r"^(Overfull|Underfull) \\([hv])box \(([^)]*)\)(.*)$").unwrap(),
        lines_range: Regex::new(r"at lines? (\d+)(?:--(\d+))?").unwrap(),
        detected_line: Regex::new(r"detected at line (\d+)").unwrap(),
        output_written: Regex::new(r#"^Output written on (.+?) \((\d+) pages?"#).unwrap(),
        quoted: Regex::new(r#"[`'"‘]([^`'"’]+)[`'"’]"#).unwrap(),
        ctx_line: Regex::new(r"^l\.(\d+)(?: (.*))?$").unwrap(),
        cs: Regex::new(r"\\(?:[A-Za-z@]+|.)").unwrap(),
        continuation: Regex::new(r"^\(([^()\s]+)\)\s+(.*)$").unwrap(),
        begin_end: Regex::new(r"\\begin\{[^}]*\}(?: on input line \d+)? ended by \\end\{").unwrap(),
        env_undef: Regex::new(r"^Environment \S+ undefined").unwrap(),
        tectonic: Regex::new(r"^(error|warning|note): (.*)$").unwrap(),
        latexmk_missing: Regex::new(r"Missing input file:? ?[`'\[]?([^'`\]]+)").unwrap(),
    })
}

fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}

/// Correspondance `fichier:ligne: message` (`-file-line-error`).
fn match_file_line(line: &str) -> Option<(String, u32, String)> {
    // Filtre rapide : il faut au moins ":<chiffre>" et ": ".
    if !line.contains(": ") {
        return None;
    }
    let c = res().file_line.captures(line)?;
    let path = c.get(1)?.as_str();
    let path = path
        .strip_prefix('"')
        .and_then(|p| p.strip_suffix('"'))
        .unwrap_or(path);
    if path.starts_with(' ') || path.starts_with('(') || path.starts_with('!') {
        return None;
    }
    if !looks_like_path(path) {
        return None;
    }
    let n: u32 = c.get(2)?.as_str().parse().ok()?;
    Some((normalize_log_path(path), n, c.get(3)?.as_str().to_string()))
}

fn is_error_start(line: &str) -> bool {
    line.starts_with("! ") || line == "!" || match_file_line(line).is_some()
}

fn first_quoted(s: &str) -> Option<String> {
    res().quoted.captures(s).map(|c| c[1].to_string())
}

/// Classe un message d'erreur. Renvoie (code, paquet, message nettoyé).
pub(crate) fn classify_error(msg: &str) -> (DiagnosticCode, Option<String>, String) {
    let m = msg.trim();
    let r = res();
    if m.starts_with("Undefined control sequence") {
        return (
            DiagnosticCode::UndefinedControlSequence,
            None,
            m.to_string(),
        );
    }
    if let Some(rest) = m
        .strip_prefix("LaTeX Error: ")
        .or_else(|| m.strip_prefix("LaTeX3 Error: "))
    {
        let code = if rest.contains("not found") && rest.starts_with("File ") {
            DiagnosticCode::MissingFile
        } else if r.env_undef.is_match(rest) {
            DiagnosticCode::UnknownEnvironment
        } else if r.begin_end.is_match(rest) {
            DiagnosticCode::BeginEndMismatch
        } else {
            DiagnosticCode::LatexError
        };
        return (code, None, rest.to_string());
    }
    if let Some(c) = r.pkg_error.captures(m) {
        let pkg = c[1].to_string();
        let rest = c[2].to_string();
        let code = if rest.contains("File ") && rest.contains("not found") {
            DiagnosticCode::MissingFile
        } else {
            DiagnosticCode::PackageError
        };
        return (code, Some(pkg), rest);
    }
    if let Some(c) = r.class_error.captures(m) {
        return (
            DiagnosticCode::ClassError,
            Some(c[1].to_string()),
            c[2].to_string(),
        );
    }
    if m.starts_with("Missing $ inserted") || m.starts_with("Display math should end with $$") {
        return (DiagnosticCode::MissingDollar, None, m.to_string());
    }
    if m.starts_with("Paragraph ended before")
        || m.starts_with("File ended while scanning")
        || m.starts_with("Runaway")
        || m.starts_with("Forbidden control sequence found while scanning")
    {
        return (DiagnosticCode::RunawayArgument, None, m.to_string());
    }
    if m.starts_with("Emergency stop") {
        return (DiagnosticCode::EmergencyStop, None, m.to_string());
    }
    if m.contains("==> Fatal error occurred") {
        return (
            DiagnosticCode::Fatal,
            None,
            m.trim_start_matches("==>").trim().to_string(),
        );
    }
    if m.starts_with("I can't find file") {
        return (DiagnosticCode::MissingFile, None, m.to_string());
    }
    (DiagnosticCode::Other, None, m.to_string())
}

/// Classe un message d'avertissement (préfixe compris). `None` = résumé ignoré.
fn classify_warning(full: &str) -> Option<(Severity, DiagnosticCode, Option<String>, String)> {
    let r = res();
    if let Some(rest) = full.strip_prefix("LaTeX Font Warning: ") {
        return Some((
            Severity::Warning,
            DiagnosticCode::FontWarning,
            None,
            rest.to_string(),
        ));
    }
    if let Some(rest) = full.strip_prefix("LaTeX Warning: ") {
        if rest.starts_with("There were undefined references")
            || rest.starts_with("There were undefined citations")
            || rest.starts_with("There were multiply-defined labels")
        {
            return None;
        }
        let code = if rest.starts_with("Reference ") && rest.contains("undefined") {
            DiagnosticCode::UndefinedReference
        } else if rest.starts_with("Citation ") && rest.contains("undefined") {
            DiagnosticCode::UndefinedCitation
        } else if rest.starts_with("Label ") && rest.contains("multiply defined") {
            DiagnosticCode::MultiplyDefinedLabel
        } else if rest.contains("Label(s) may have changed") || rest.contains("Rerun to get") {
            DiagnosticCode::RerunNeeded
        } else if rest.starts_with("File ") && rest.contains("not found") {
            DiagnosticCode::MissingFile
        } else {
            DiagnosticCode::LatexWarning
        };
        return Some((Severity::Warning, code, None, rest.to_string()));
    }
    if let Some(c) = r.pkg_warning.captures(full) {
        let pkg = c[1].to_string();
        let rest = c[2].to_string();
        let code = if rest.starts_with("Citation") && rest.contains("undefined") {
            DiagnosticCode::UndefinedCitation
        } else if rest.starts_with("Reference") && rest.contains("undefined") {
            DiagnosticCode::UndefinedReference
        } else if rest.contains("Rerun to get")
            || rest.contains("Rerun LaTeX")
            || rest.contains("rerun LaTeX")
        {
            DiagnosticCode::RerunNeeded
        } else {
            DiagnosticCode::PackageWarning
        };
        return Some((Severity::Warning, code, Some(pkg), rest));
    }
    if let Some(c) = r.class_warning.captures(full) {
        return Some((
            Severity::Warning,
            DiagnosticCode::ClassWarning,
            Some(c[1].to_string()),
            c[2].to_string(),
        ));
    }
    None
}

fn is_warning_start(line: &str) -> bool {
    line.starts_with("LaTeX Warning:")
        || line.starts_with("LaTeX Font Warning:")
        || (line.starts_with("Package ") && line.contains(" Warning:"))
        || (line.starts_with("Class ") && line.contains(" Warning:"))
}

fn input_line(msg: &str) -> Option<u32> {
    res()
        .input_line
        .captures(msg)
        .and_then(|c| c[1].parse().ok())
}

fn note_rerun(out: &mut ParsedLog, line: &str) {
    if line.contains("Rerun to get")
        || line.contains("Label(s) may have changed")
        || line.contains("Rerun LaTeX")
        || line.contains("Please rerun LaTeX")
        || line.contains("rerun LaTeX")
    {
        out.rerun_needed = true;
    }
    if line.contains("Please (re)run Biber")
        || line.contains("Please (re)run BibTeX")
        || line.contains("Please rerun BibTeX")
        || line.contains("Please rerun Biber")
    {
        out.bib_rerun_needed = true;
    }
}

struct ErrorBlock {
    entry: LogEntry,
    next: usize,
}

/// Analyse un bloc d'erreur qui commence à `lines[start]`.
fn parse_error_block(
    lines: &[Line<'_>],
    start: usize,
    file: Option<String>,
    line_no: Option<u32>,
    msg: &str,
    runaway: Option<String>,
    source: EntrySource,
) -> ErrorBlock {
    let r = res();
    let (mut code, package, mut message) = classify_error(msg);
    let mut raw = vec![lines[start].text.to_string()];
    let mut j = start + 1;
    // Lignes de continuation `(paquet)   suite du message`.
    while j < lines.len() && raw.len() < 12 {
        let t = &lines[j].text;
        match r.continuation.captures(t) {
            Some(c) if package.as_deref() == Some(&c[1]) || &c[1] == "LaTeX" => {
                message.push(' ');
                message.push_str(c[2].trim());
                raw.push(t.to_string());
                j += 1;
            }
            _ => break,
        }
    }
    // Recherche du contexte `l.<n>` en évitant de traverser une autre erreur.
    let mut ctx_top: Option<String> = None;
    let mut ctx_line: Option<u32> = None;
    let mut detail_lines: Vec<String> = Vec::new();
    let mut k = j;
    let limit = (j + 30).min(lines.len());
    let mut end = j;
    while k < limit {
        let t: &str = &lines[k].text;
        if is_error_start(t) || t.starts_with("Runaway argument?") {
            break;
        }
        if let Some(c) = r.ctx_line.captures(t) {
            ctx_line = c[1].parse().ok();
            if ctx_top.is_none() {
                ctx_top = Some(c.get(2).map(|m| m.as_str().to_string()).unwrap_or_default());
            }
            raw.extend(lines[j..=k].iter().map(|l| l.text.to_string()));
            detail_lines.push(t.trim_end().to_string());
            end = k + 1;
            if k + 1 < lines.len() && !is_error_start(&lines[k + 1].text) {
                let bottom = lines[k + 1].text.trim_end();
                if !bottom.trim().is_empty() {
                    detail_lines.push(bottom.to_string());
                }
                raw.push(lines[k + 1].text.to_string());
                end = k + 2;
            }
            break;
        }
        if t.starts_with('<') && ctx_top.is_none() {
            ctx_top = Some(t.to_string());
        }
        k += 1;
    }
    if ctx_line.is_none() {
        end = j;
    }
    let command = if code == DiagnosticCode::UndefinedControlSequence {
        ctx_top
            .as_deref()
            .and_then(|top| r.cs.find_iter(top).last().map(|m| m.as_str().to_string()))
    } else {
        None
    };
    if code == DiagnosticCode::Other && runaway.is_some() {
        code = DiagnosticCode::RunawayArgument;
    }
    let mut detail = if detail_lines.is_empty() {
        None
    } else {
        Some(detail_lines.join("\n"))
    };
    if let Some(rw) = runaway {
        message = format!("Runaway argument? {message}");
        detail = Some(match detail {
            Some(d) => format!("{rw}\n{d}"),
            None => rw,
        });
    }
    let entry = LogEntry {
        severity: Severity::Error,
        code,
        file,
        line: line_no.or(ctx_line),
        end_line: None,
        message: truncate(&message, 2000),
        detail,
        command,
        package,
        log_line: lines[start].log_line,
        raw: truncate(&raw.join("\n"), 4000),
        source,
    };
    ErrorBlock {
        entry,
        next: end.max(start + 1),
    }
}

fn push_missing(out: &mut ParsedLog, e: &LogEntry) {
    if e.code == DiagnosticCode::MissingFile
        && let Some(name) = first_quoted(&e.message)
        && !out.missing_files.contains(&name)
    {
        out.missing_files.push(name);
    }
}

/// Analyse d'un journal de moteur TeX.
pub fn parse_tex(text: &str, ctx: &LogContext) -> ParsedLog {
    let r = res();
    let lines = logical_lines(text, ctx.max_print_line);
    let mut out = ParsedLog::default();
    let mut stack = FileStack::new();
    let mut runaway: Option<String> = None;
    let mut i = 0;
    while i < lines.len() {
        let line: &str = &lines[i].text;
        let log_line = lines[i].log_line;

        // 1. Erreurs au format -file-line-error.
        if let Some((file, n, msg)) = match_file_line(line) {
            // Un avertissement LaTeX n'est jamais préfixé ; si c'est le cas (Tectonic), le traiter ailleurs.
            let b = parse_error_block(
                &lines,
                i,
                Some(file),
                Some(n),
                &msg,
                runaway.take(),
                EntrySource::Latex,
            );
            if matches!(
                b.entry.code,
                DiagnosticCode::EmergencyStop | DiagnosticCode::Fatal
            ) {
                out.fatal = true;
            }
            push_missing(&mut out, &b.entry);
            out.entries.push(b.entry);
            i = b.next;
            continue;
        }
        // 2. Erreurs `! message`.
        if let Some(msg) = line
            .strip_prefix("! ")
            .or(if line == "!" { Some("") } else { None })
        {
            let msg = msg.trim();
            if msg.is_empty() {
                i += 1;
                continue;
            }
            let file = if msg.contains("==> Fatal error occurred") {
                None
            } else {
                stack.current().map(|s| s.to_string())
            };
            let b = parse_error_block(
                &lines,
                i,
                file,
                None,
                msg,
                runaway.take(),
                EntrySource::Latex,
            );
            if matches!(
                b.entry.code,
                DiagnosticCode::EmergencyStop | DiagnosticCode::Fatal
            ) {
                out.fatal = true;
            }
            push_missing(&mut out, &b.entry);
            out.entries.push(b.entry);
            i = b.next;
            continue;
        }
        // 3. Argument non terminé : la ligne suivante est le texte de l'argument.
        if line.starts_with("Runaway argument?")
            || line.starts_with("Runaway definition?")
            || line.starts_with("Runaway text?")
        {
            let arg = lines
                .get(i + 1)
                .map(|l| l.text.to_string())
                .unwrap_or_default();
            runaway = Some(arg);
            i += 2;
            continue;
        }
        // 4. Avertissements LaTeX, de paquet, de classe.
        if is_warning_start(line) {
            note_rerun(&mut out, line);
            let mut full = line.to_string();
            let mut raw = vec![line.to_string()];
            let cont_name = if line.starts_with("LaTeX Font") {
                Some("Font".to_string())
            } else if line.starts_with("LaTeX Warning") {
                Some("LaTeX".to_string())
            } else {
                line.split_whitespace().nth(1).map(|s| s.to_string())
            };
            let mut j = i + 1;
            while j < lines.len() && raw.len() < 12 {
                let t: &str = &lines[j].text;
                let is_cont = match r.continuation.captures(t) {
                    Some(c) => cont_name.as_deref() == Some(&c[1]),
                    None => {
                        line.starts_with("LaTeX Warning")
                            && t.starts_with("    ")
                            && !t.trim().is_empty()
                    }
                };
                if !is_cont {
                    break;
                }
                note_rerun(&mut out, t);
                let piece = match r.continuation.captures(t) {
                    Some(c) => c[2].trim().to_string(),
                    None => t.trim().to_string(),
                };
                full.push(' ');
                full.push_str(&piece);
                raw.push(t.to_string());
                j += 1;
            }
            if let Some((severity, code, package, message)) = classify_warning(&full) {
                let entry = LogEntry {
                    severity,
                    code,
                    file: stack.current().map(|s| s.to_string()),
                    line: input_line(&message),
                    end_line: None,
                    message: truncate(&message, 2000),
                    detail: None,
                    command: None,
                    package,
                    log_line,
                    raw: raw.join("\n"),
                    source: EntrySource::Latex,
                };
                push_missing(&mut out, &entry);
                out.entries.push(entry);
            }
            i = j;
            continue;
        }
        // 5. Bad boxes.
        if (line.starts_with("Overfull \\") || line.starts_with("Underfull \\"))
            && let Some(c) = r.badbox.captures(line)
        {
            let code = match (&c[1], &c[2]) {
                ("Overfull", "h") => DiagnosticCode::OverfullHbox,
                ("Overfull", _) => DiagnosticCode::OverfullVbox,
                ("Underfull", "h") => DiagnosticCode::UnderfullHbox,
                _ => DiagnosticCode::UnderfullVbox,
            };
            let (l1, l2) = if let Some(m) = r.lines_range.captures(line) {
                (
                    m[1].parse::<u32>().ok(),
                    m.get(2).and_then(|x| x.as_str().parse::<u32>().ok()),
                )
            } else if let Some(m) = r.detected_line.captures(line) {
                (m[1].parse::<u32>().ok(), None)
            } else {
                (None, None)
            };
            // Contenu de la boîte jusqu'à la ligne vide (jamais donné à la pile de fichiers).
            let mut j = i + 1;
            let mut detail = None;
            while j < lines.len() && j < i + 20 {
                let t: &str = &lines[j].text;
                if t.trim().is_empty() {
                    j += 1;
                    break;
                }
                if is_error_start(t)
                    || is_warning_start(t)
                    || t.starts_with("Overfull \\")
                    || t.starts_with("Underfull \\")
                {
                    break;
                }
                if detail.is_none() && t.trim() != "[]" {
                    detail = Some(truncate(t.trim(), 200));
                }
                j += 1;
            }
            out.entries.push(LogEntry {
                severity: Severity::Badbox,
                code,
                file: stack.current().map(|s| s.to_string()),
                line: l1,
                end_line: l2.filter(|&e| Some(e) != l1),
                message: line.trim_end_matches(" []").trim().to_string(),
                detail,
                command: None,
                package: None,
                log_line,
                raw: line.to_string(),
                source: EntrySource::Latex,
            });
            i = j;
            continue;
        }
        // 6. Caractères manquants (polices).
        if line.starts_with("Missing character: There is no") {
            out.entries.push(LogEntry {
                severity: Severity::Warning,
                code: DiagnosticCode::FontWarning,
                file: stack.current().map(|s| s.to_string()),
                line: None,
                end_line: None,
                message: line.trim_end_matches('!').to_string(),
                detail: None,
                command: None,
                package: None,
                log_line,
                raw: line.to_string(),
                source: EntrySource::Latex,
            });
            i += 1;
            continue;
        }
        // 7. Avertissements des moteurs (pdfTeX, LuaTeX, XeTeX).
        if line.starts_with("pdfTeX warning")
            || line.starts_with("LuaTeX warning")
            || line.starts_with("XeTeX warning")
        {
            out.entries.push(LogEntry {
                severity: Severity::Warning,
                code: DiagnosticCode::Other,
                file: stack.current().map(|s| s.to_string()),
                line: None,
                end_line: None,
                message: truncate(line, 2000),
                detail: None,
                command: None,
                package: None,
                log_line,
                raw: line.to_string(),
                source: EntrySource::Latex,
            });
            stack.feed_line(line);
            i += 1;
            continue;
        }
        // 8. Fichier inclus absent (`\include` d'un fichier inexistant).
        if let Some(rest) = line.strip_prefix("No file ") {
            let name = rest.trim_end_matches('.').trim();
            if name.ends_with(".tex") {
                out.entries.push(LogEntry {
                    severity: Severity::Warning,
                    code: DiagnosticCode::MissingFile,
                    file: stack.current().map(|s| s.to_string()),
                    line: None,
                    end_line: None,
                    message: line.to_string(),
                    detail: None,
                    command: None,
                    package: None,
                    log_line,
                    raw: line.to_string(),
                    source: EntrySource::Latex,
                });
                if !out.missing_files.iter().any(|f| f == name) {
                    out.missing_files.push(name.to_string());
                }
            }
            i += 1;
            continue;
        }
        // 9. PDF produit.
        if line.starts_with("Output written on ") {
            if let Some(c) = r.output_written.captures(line) {
                out.output_file = Some(normalize_log_path(&c[1]));
                out.pages = c[2].parse().ok();
            }
            i += 1;
            continue;
        }
        note_rerun(&mut out, line);
        stack.feed_line(line);
        i += 1;
    }
    out
}

/// Sortie de latexmk : seules les lignes `Latexmk:` et les messages propres à latexmk sont retenus.
pub fn parse_latexmk(text: &str) -> ParsedLog {
    let r = res();
    let mut out = ParsedLog::default();
    let mut pending_missing: Vec<(usize, Option<String>)> = Vec::new();
    let mut latexmk_failed = false;
    for (idx, line) in crate::tokenizer::physical_lines(text).enumerate() {
        let log_line = (idx + 1) as u32;
        let t = line.trim();
        let mk = |severity, code, message: String| LogEntry {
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
            raw: line.to_string(),
            source: EntrySource::Latexmk,
        };
        if t.contains("script engine could not be found") {
            out.entries.push(mk(
                Severity::Error,
                DiagnosticCode::Fatal,
                "latexmk ne peut pas s'exécuter : Perl introuvable (The script engine could not be found).".into(),
            ));
            out.fatal = true;
            continue;
        }
        let Some(rest) = t.strip_prefix("Latexmk:").map(str::trim) else {
            continue;
        };
        if rest.starts_with("Missing input file") {
            let name = r
                .latexmk_missing
                .captures(rest)
                .map(|c| c[1].trim().to_string());
            if let Some(n) = &name
                && !out.missing_files.contains(n)
            {
                out.missing_files.push(n.clone());
            }
            // latexmk annonce aussi, entre deux passes, les fichiers auxiliaires qu'il va produire
            // lui-même (`.toc`, `.aux`, `.bbl`...) : ce n'est une erreur que si la construction échoue
            // (résolu après la boucle, voir `latexmk_failed`).
            out.entries.push(mk(
                Severity::Error,
                DiagnosticCode::MissingFile,
                rest.to_string(),
            ));
            pending_missing.push((out.entries.len() - 1, name));
        } else if rest.starts_with("Could not find file") || rest.contains("Cannot find file") {
            out.entries.push(mk(
                Severity::Error,
                DiagnosticCode::MissingFile,
                rest.to_string(),
            ));
        } else if rest.starts_with("Errors, so I did not complete making targets") {
            latexmk_failed = true;
            out.entries
                .push(mk(Severity::Error, DiagnosticCode::Other, rest.to_string()));
        } else if rest.contains("gave an error") || rest.starts_with("Failure to make") {
            out.entries
                .push(mk(Severity::Info, DiagnosticCode::Other, rest.to_string()));
        }
    }
    if !latexmk_failed && !out.fatal {
        // Construction terminée : les fichiers « manquants » annoncés en cours de route étaient des
        // fichiers intermédiaires produits par une passe suivante. Une absence réelle (\\input d'un
        // fichier inexistant) reste signalée par le journal TeX lui-même.
        for (i, _) in pending_missing.iter().rev() {
            out.entries.remove(*i);
        }
        let gone: Vec<String> = pending_missing.into_iter().filter_map(|(_, n)| n).collect();
        out.missing_files.retain(|m| !gone.contains(m));
    }
    out
}

/// Sortie de Tectonic (`error:`, `warning:`, `note:`).
pub fn parse_tectonic(text: &str) -> ParsedLog {
    let r = res();
    let mut out = ParsedLog::default();
    for (idx, line) in crate::tokenizer::physical_lines(text).enumerate() {
        let Some(c) = r.tectonic.captures(line) else {
            continue;
        };
        let kind = &c[1];
        let body = c[2].trim();
        if kind == "note" {
            if body.starts_with("Rerunning") {
                out.rerun_needed = true;
            }
            continue;
        }
        if body.starts_with("halted on potentially-recoverable error")
            || body.starts_with("warnings were issued by the TeX engine")
            || body.contains("engine had an error")
            || body.starts_with("accessing absolute path")
        {
            continue;
        }
        let (file, line_no, msg) = match match_file_line(body) {
            Some((f, n, m)) => (Some(f), Some(n), m),
            None => (None, None, body.to_string()),
        };
        let (severity, code, package, message) = if kind == "error" {
            let (code, package, message) = classify_error(&msg);
            (Severity::Error, code, package, message)
        } else if let Some((s, code, package, message)) = classify_warning(&msg) {
            (s, code, package, message)
        } else if msg.starts_with("Overfull") || msg.starts_with("Underfull") {
            let code = if msg.starts_with("Overfull \\h") {
                DiagnosticCode::OverfullHbox
            } else if msg.starts_with("Overfull") {
                DiagnosticCode::OverfullVbox
            } else if msg.starts_with("Underfull \\h") {
                DiagnosticCode::UnderfullHbox
            } else {
                DiagnosticCode::UnderfullVbox
            };
            (Severity::Badbox, code, None, msg.clone())
        } else {
            (Severity::Warning, DiagnosticCode::Other, None, msg.clone())
        };
        let entry = LogEntry {
            severity,
            code,
            file,
            line: line_no.or_else(|| input_line(&message)),
            end_line: None,
            message,
            detail: None,
            command: None,
            package,
            log_line: (idx + 1) as u32,
            raw: line.to_string(),
            source: EntrySource::Tectonic,
        };
        if matches!(
            entry.code,
            DiagnosticCode::EmergencyStop | DiagnosticCode::Fatal
        ) {
            out.fatal = true;
        }
        push_missing(&mut out, &entry);
        out.entries.push(entry);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_line_matcher() {
        assert_eq!(
            match_file_line("./main.tex:5: Undefined control sequence.")
                .unwrap()
                .1,
            5
        );
        let (f, _, _) =
            match_file_line("C:/Users/x/Mémoire 2026/chapitre 1.tex:12: Missing $ inserted.")
                .unwrap();
        assert_eq!(f, "C:/Users/x/Mémoire 2026/chapitre 1.tex");
        assert!(match_file_line("Package: hyperref 2025/07/01 v7.01").is_none());
        assert!(match_file_line("! Undefined control sequence.").is_none());
    }

    #[test]
    fn classify() {
        assert_eq!(
            classify_error("LaTeX Error: File `foo.sty' not found.").0,
            DiagnosticCode::MissingFile
        );
        assert_eq!(
            classify_error("LaTeX Error: Environment foo undefined.").0,
            DiagnosticCode::UnknownEnvironment
        );
        assert_eq!(
            classify_error(
                "LaTeX Error: \\begin{itemize} on input line 5 ended by \\end{enumerate}."
            )
            .0,
            DiagnosticCode::BeginEndMismatch
        );
        let (c, p, m) = classify_error("Package siunitx Error: Invalid number 'abc'.");
        assert_eq!(
            (c, p.as_deref(), m.as_str()),
            (
                DiagnosticCode::PackageError,
                Some("siunitx"),
                "Invalid number 'abc'."
            )
        );
    }
}
