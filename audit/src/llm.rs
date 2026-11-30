// SPDX-License-Identifier: GPL-3.0-or-later
//! Client Ollama minimal pour le niveau 2 (Palier 3, tranche F).
//!
//! Garanties :
//! - **loopback uniquement** (`127.0.0.1`, `localhost`, `[::1]`) : aucune
//!   donnée du dépôt ne quitte la machine ;
//! - **zéro nouvelle dépendance** : HTTP/1.1 minimal sur `std::net::TcpStream`
//!   (`POST /api/chat`, `stream: false`) ;
//! - **dégradation douce** : si Ollama est absent, hors délai ou en erreur,
//!   l'audit continue sans échouer et consigne l'indisponibilité dans
//!   `AgentReport::reasoning`.

use std::fmt::Write as _;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

use serde_json::{Value, json};

use crate::{AgentReport, AuditContext, AuditError, LlmConfig, Result, Severity};

/// Nom de la variable d'environnement définissant le modèle Ollama par défaut
/// (spec Palier 3 §LLM).
pub const ENV_MODEL: &str = "CARTOUCHE_AUDIT_MODEL";

/// Modèle par défaut si ni `--llm-model` ni `CARTOUCHE_AUDIT_MODEL` ne sont
/// fournis.
pub const DEFAULT_MODEL: &str = "llama3.2";

const READ_TIMEOUT: Duration = Duration::from_secs(60);
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_FINDINGS_IN_PROMPT: usize = 25;
const MAX_DETAIL_CHARS: usize = 400;

const SYSTEM_PROMPT: &str = "\
Tu es un auditeur technique Rust assistant un développeur.
Tu reçois les findings bruts produits par un outil déterministe (cargo deny, clippy, cargo test, cargo metadata, cargo bench).
Résume les priorités en français, regroupe les causes racines probables et propose l'ordre de correction.
Règles strictes :
- N'invente jamais de finding absent des données fournies.
- Reste concis (5 à 12 lignes maximum), factuel et directement actionnable.";

/// Enrichit un `AgentReport` au N2 via Ollama si `ctx.llm` est configuré.
/// Ne modifie jamais les findings déterministes produits au N1.
pub fn refine_report(mut prev: AgentReport, ctx: &AuditContext) -> AgentReport {
    let Some(llm) = &ctx.llm else {
        return prev;
    };
    if prev.findings.is_empty() {
        prev.reasoning = Some("Aucun finding à analyser.".into());
        return prev;
    }

    let prompt = build_prompt(&prev);
    match chat(llm, SYSTEM_PROMPT, &prompt) {
        Ok(text) => prev.reasoning = Some(text),
        Err(e) => {
            tracing::warn!(agent = %prev.agent, error = %e, "raisonnement LLM indisponible");
            prev.reasoning = Some(format!("Raisonnement LLM indisponible : {e}"));
        }
    }
    prev
}

/// Appelle `POST <host>/api/chat` (`stream: false`) sur un hôte loopback.
pub fn chat(cfg: &LlmConfig, system: &str, user: &str) -> Result<String> {
    let (connect_addr, host_header, base_path) = parse_loopback_host(&cfg.host)?;
    let path = format!("{base_path}/api/chat");
    let body = serde_json::to_string(&json!({
        "model": cfg.model,
        "stream": false,
        "messages": [
            {"role": "system", "content": system},
            {"role": "user", "content": user},
        ]
    }))?;

    let mut stream = TcpStream::connect(&connect_addr)?;
    stream.set_read_timeout(Some(READ_TIMEOUT))?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;

    let req = format!(
        "POST {path} HTTP/1.1\r\n\
         Host: {host_header}\r\n\
         Content-Type: application/json\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\r\n\
         {body}",
        body.len()
    );
    stream.write_all(req.as_bytes())?;
    stream.flush()?;

    let mut raw = Vec::new();
    stream.read_to_end(&mut raw)?;
    parse_ollama_response(&raw)
}

/// Valide que l'URL vise uniquement `http://` sur un hôte loopback et renvoie
/// `(connect_addr, host_header, base_path)`.
fn parse_loopback_host(raw: &str) -> Result<(String, String, String)> {
    let trimmed = raw.trim().trim_end_matches('/');
    let rest = trimmed.strip_prefix("http://").ok_or_else(|| {
        AuditError::Config(format!(
            "hôte LLM refusé : `{raw}` (seul `http://` sur loopback local est autorisé)"
        ))
    })?;

    let (authority, base_path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], rest[idx..].trim_end_matches('/').to_string()),
        None => (rest, String::new()),
    };

    let (host, port) = if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6, tail)) = after_open.split_once(']') else {
            return Err(AuditError::Config(format!(
                "adresse IPv6 invalide : `{raw}`"
            )));
        };
        let port = match tail.strip_prefix(':') {
            Some(p) => p
                .parse::<u16>()
                .map_err(|_| AuditError::Config(format!("port invalide dans `{raw}`")))?,
            None if tail.is_empty() => 11434,
            None => {
                return Err(AuditError::Config(format!(
                    "autorité invalide dans `{raw}`"
                )));
            }
        };
        (format!("[{ipv6}]"), port)
    } else {
        match authority.rsplit_once(':') {
            Some((h, p)) => {
                let port = p
                    .parse::<u16>()
                    .map_err(|_| AuditError::Config(format!("port invalide dans `{raw}`")))?;
                (h.to_string(), port)
            }
            None => (authority.to_string(), 11434),
        }
    };

    let host_lc = host.to_ascii_lowercase();
    let is_loopback = host_lc == "127.0.0.1" || host_lc == "localhost" || host_lc == "[::1]";
    if !is_loopback {
        return Err(AuditError::Config(format!(
            "hôte LLM non-loopback refusé : `{host}` (autorisés : 127.0.0.1, localhost, [::1])"
        )));
    }

    let addr = format!("{host}:{port}");
    Ok((addr.clone(), addr, base_path))
}

fn parse_ollama_response(raw: &[u8]) -> Result<String> {
    let sep = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| AuditError::Config("réponse HTTP Ollama malformée".into()))?;
    let head = String::from_utf8_lossy(&raw[..sep]);
    let mut body = &raw[sep + 4..];

    let status_line = head.lines().next().unwrap_or("");
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);

    let is_chunked = head.lines().any(|l| {
        let lower = l.to_ascii_lowercase();
        lower.starts_with("transfer-encoding:") && lower.contains("chunked")
    });
    let decoded;
    if is_chunked {
        decoded = decode_chunked(body)?;
        body = &decoded;
    }

    if !(200..300).contains(&status_code) {
        let snippet = String::from_utf8_lossy(body);
        let snippet: String = snippet.chars().take(200).collect();
        return Err(AuditError::Config(format!(
            "Ollama a répondu HTTP {status_code} : {}",
            snippet.trim()
        )));
    }

    let val: Value = serde_json::from_slice(body)?;
    if let Some(err) = val.get("error").and_then(Value::as_str) {
        return Err(AuditError::Config(format!("erreur Ollama : {err}")));
    }
    let content = val["message"]["content"]
        .as_str()
        .or_else(|| val["response"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AuditError::Config("réponse Ollama sans champ message.content".into()))?;
    Ok(content.to_string())
}

fn decode_chunked(mut data: &[u8]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let Some(pos) = data.windows(2).position(|w| w == b"\r\n") else {
            return Err(AuditError::Config(
                "corps HTTP chunked tronqué depuis Ollama".into(),
            ));
        };
        let size_str = std::str::from_utf8(&data[..pos])
            .map_err(|_| AuditError::Config("en-tête de chunk invalide".into()))?
            .split(';')
            .next()
            .unwrap_or("")
            .trim();
        let size = usize::from_str_radix(size_str, 16)
            .map_err(|_| AuditError::Config(format!("taille de chunk invalide : `{size_str}`")))?;
        data = &data[pos + 2..];
        if size == 0 {
            break;
        }
        if data.len() < size + 2 {
            return Err(AuditError::Config("chunk HTTP incomplet".into()));
        }
        out.extend_from_slice(&data[..size]);
        data = &data[size + 2..];
    }
    Ok(out)
}

fn build_prompt(report: &AgentReport) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "Agent : {}\nFindings ({} au total) :",
        report.agent,
        report.findings.len()
    );
    for f in report.findings.iter().take(MAX_FINDINGS_IN_PROMPT) {
        let sev = match f.severity {
            Severity::Info => "Info",
            Severity::Warning => "Warning",
            Severity::Error => "Error",
            Severity::Critical => "Critical",
        };
        let _ = writeln!(s, "- [{sev}] {} ({}) : {}", f.id, f.source_tool, f.summary);
        if let Some(loc) = &f.location {
            let _ = writeln!(s, "  loc: {}:{}", loc.rel, loc.line.unwrap_or(0));
        }
        let detail: String = f.detail.trim().chars().take(MAX_DETAIL_CHARS).collect();
        if !detail.is_empty() && detail != f.summary {
            let _ = writeln!(s, "  detail: {detail}");
        }
    }
    if report.findings.len() > MAX_FINDINGS_IN_PROMPT {
        let _ = writeln!(
            s,
            "(... {} autres findings omis pour la synthèse)",
            report.findings.len() - MAX_FINDINGS_IN_PROMPT
        );
    }
    s
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::PathBuf;
    use std::thread;

    use super::*;
    use crate::{Finding, Level};
    use pretty_assertions::assert_eq;

    fn spawn_mock_server(response: String) -> (String, thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            let (mut sock, _) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let n = sock.read(&mut buf).unwrap_or(0);
            let _ = sock.write_all(response.as_bytes());
            let _ = sock.flush();
            String::from_utf8_lossy(&buf[..n]).into_owned()
        });
        (format!("http://{addr}"), handle)
    }

    #[test]
    fn rejects_non_loopback_hosts() {
        assert!(parse_loopback_host("http://example.com:11434").is_err());
        assert!(parse_loopback_host("https://127.0.0.1:11434").is_err());
        assert!(parse_loopback_host("http://192.168.1.10:11434").is_err());
        assert!(parse_loopback_host("http://127.0.0.1:11434").is_ok());
        assert!(parse_loopback_host("http://localhost").is_ok());
        assert!(parse_loopback_host("http://[::1]:11434").is_ok());
    }

    #[test]
    fn chat_parses_content_length_response() {
        let body = r#"{"message":{"role":"assistant","content":"Priorité 1 : corriger clippy."}}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let (host, h) = spawn_mock_server(resp);
        let cfg = LlmConfig {
            host,
            model: "qwen3.5:4b".into(),
        };
        let out = chat(&cfg, "sys", "user").unwrap();
        let req = h.join().unwrap();
        assert_eq!(out, "Priorité 1 : corriger clippy.");
        assert!(req.starts_with("POST /api/chat HTTP/1.1\r\n"));
        assert!(req.contains("\"model\":\"qwen3.5:4b\""));
    }

    #[test]
    fn chat_decodes_chunked_response() {
        let part1 = r#"{"message":{"content":"Synt"#;
        let part2 = r#"hèse OK"}}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n{:x}\r\n{part1}\r\n{:x}\r\n{part2}\r\n0\r\n\r\n",
            part1.len(),
            part2.len()
        );
        let (host, h) = spawn_mock_server(resp);
        let cfg = LlmConfig {
            host,
            model: "llama3.2".into(),
        };
        let out = chat(&cfg, "sys", "user").unwrap();
        let _ = h.join();
        assert_eq!(out, "Synthèse OK");
    }

    #[test]
    fn refine_degrades_gracefully_on_http_error() {
        let resp = "HTTP/1.1 500 Internal Server Error\r\nContent-Length: 4\r\n\r\nboom".into();
        let (host, h) = spawn_mock_server(resp);
        let ctx = AuditContext {
            repo: PathBuf::from("."),
            level: Level::DeepMulti,
            trace_dir: PathBuf::from("."),
            kb_path: None,
            llm: Some(LlmConfig {
                host,
                model: "llama3.2".into(),
            }),
        };
        let prev = AgentReport {
            agent: "quality".into(),
            findings: vec![Finding {
                id: "q/1".into(),
                severity: Severity::Warning,
                category: "quality".into(),
                summary: "warn".into(),
                detail: "d".into(),
                source_tool: "clippy".into(),
                location: None,
            }],
            tool_outputs: Vec::new(),
            reasoning: None,
            started_at: String::new(),
            duration_ms: 1,
        };
        let refined = refine_report(prev, &ctx);
        let _ = h.join();
        let r = refined.reasoning.unwrap();
        assert!(r.contains("indisponible"));
        assert!(r.contains("500"));
    }
}
