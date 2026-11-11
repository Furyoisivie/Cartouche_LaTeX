// SPDX-License-Identifier: GPL-3.0-or-later
//! Client HTTP Ollama (AI-01 à AI-07) : `/api/version`, `/api/tags`,
//! `/api/show`, `/api/ps`, `/api/chat` (flux NDJSON), `/api/pull`,
//! `/api/generate` (point d'extension FIM v1).

use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::*;

pub const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);

#[derive(Clone)]
pub struct OllamaClient {
    pub http: reqwest::Client,
    pub host: String,
}

fn offline(host: &str) -> IpcError {
    let h = host
        .trim_start_matches("http://")
        .trim_start_matches("https://")
        .trim_end_matches('/');
    IpcError::new(
        ErrorCode::OllamaOffline,
        format!("Ollama ne répond pas sur {h}."),
    )
}

fn net_err(host: &str, e: reqwest::Error) -> IpcError {
    if e.is_connect() || e.is_timeout() {
        offline(host)
    } else {
        IpcError::new(
            ErrorCode::Network,
            format!("Erreur réseau avec Ollama : {e}"),
        )
    }
}

/// Taille maximale d'une ligne NDJSON (M-3). La dernière ligne de
/// `/api/generate` porte le tableau `context` (quelques octets par jeton,
/// soit ~1 Mio pour 128 k jetons) : la limite garde une marge confortable.
pub const NDJSON_LINE_MAX: usize = 4 * 1024 * 1024;

/// Lecture d'un flux NDJSON ligne par ligne. Comme une ligne mal formée, une
/// ligne de plus de `max` octets est ignorée (M-3) : le tampon reste borné.
pub struct NdjsonReader {
    buf: Vec<u8>,
    max: usize,
    /// Une ligne trop longue est en cours : ses octets sont jetés jusqu'au `\n`.
    skipping: bool,
}

impl NdjsonReader {
    pub fn new() -> Self {
        Self::with_max(NDJSON_LINE_MAX)
    }
    pub fn with_max(max: usize) -> Self {
        Self {
            buf: Vec::new(),
            max,
            skipping: false,
        }
    }
    fn parse(line: &[u8]) -> Option<Value> {
        let t = String::from_utf8_lossy(line);
        let t = t.trim();
        if t.is_empty() {
            None
        } else {
            serde_json::from_str::<Value>(t).ok()
        }
    }
    pub fn push(&mut self, chunk: &[u8]) -> Vec<Value> {
        let mut out = Vec::new();
        let mut chunk = chunk;
        if self.skipping {
            match chunk.iter().position(|&b| b == b'\n') {
                Some(p) => {
                    self.skipping = false;
                    chunk = &chunk[p + 1..];
                }
                None => return out,
            }
        }
        // Le découpage se fait sur les octets : un caractère UTF-8 coupé entre
        // deux blocs est recollé avant le décodage de la ligne.
        self.buf.extend_from_slice(chunk);
        let mut start = 0;
        while let Some(p) = self.buf[start..].iter().position(|&b| b == b'\n') {
            let line = &self.buf[start..start + p + 1];
            if line.len() <= self.max
                && let Some(v) = Self::parse(line)
            {
                out.push(v);
            }
            start += p + 1;
        }
        self.buf.drain(..start);
        if self.buf.len() > self.max {
            self.buf.clear();
            self.skipping = true;
        }
        out
    }
    pub fn finish(&mut self) -> Option<Value> {
        let skipped = std::mem::replace(&mut self.skipping, false);
        let v = if skipped {
            None
        } else {
            Self::parse(&self.buf)
        };
        self.buf.clear();
        v
    }
}

impl Default for NdjsonReader {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Deserialize)]
struct TagsResp {
    #[serde(default)]
    models: Vec<TagModel>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TagModel {
    pub name: String,
    #[serde(default)]
    pub digest: String,
    #[serde(default)]
    pub size: u64,
    #[serde(default)]
    pub modified_at: Option<String>,
    #[serde(default)]
    pub details: Option<TagDetails>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct TagDetails {
    #[serde(default)]
    pub family: Option<String>,
    #[serde(default)]
    pub parameter_size: Option<String>,
    #[serde(default)]
    pub quantization_level: Option<String>,
}

#[derive(Debug, Clone, Deserialize, serde::Serialize)]
pub struct ShowInfo {
    #[serde(default)]
    pub capabilities: Vec<String>,
    #[serde(default)]
    pub template: String,
    #[serde(default)]
    pub context_length: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct PsResp {
    #[serde(default)]
    models: Vec<PsModel>,
}

#[derive(Debug, Deserialize)]
struct PsModel {
    name: String,
    #[serde(default)]
    size: u64,
    #[serde(default)]
    size_vram: u64,
    #[serde(default)]
    expires_at: Option<String>,
}

/// Conversion RFC 3339 vers millisecondes Unix (sans dépendance de date).
pub fn parse_rfc3339_ms(s: &str) -> Option<i64> {
    // AAAA-MM-JJTHH:MM:SS(.fff...)(Z|±HH:MM)
    let b = s.as_bytes();
    if b.len() < 19 {
        return None;
    }
    let num = |a: usize, l: usize| s.get(a..a + l)?.parse::<i64>().ok();
    let (y, mo, d, h, mi, se) = (
        num(0, 4)?,
        num(5, 2)?,
        num(8, 2)?,
        num(11, 2)?,
        num(14, 2)?,
        num(17, 2)?,
    );
    let mut i = 19;
    let mut frac_ms = 0i64;
    if b.get(i) == Some(&b'.') {
        let start = i + 1;
        let mut j = start;
        while j < b.len() && b[j].is_ascii_digit() {
            j += 1;
        }
        let digits = &s[start..j];
        let ms = format!("{:0<3}", &digits[..digits.len().min(3)]);
        frac_ms = ms.parse().unwrap_or(0);
        i = j;
    }
    let offset_min = match b.get(i) {
        Some(b'Z') | Some(b'z') | None => 0,
        Some(b'+') | Some(b'-') => {
            let sign = if b[i] == b'-' { -1 } else { 1 };
            let oh = num(i + 1, 2)?;
            let om = num(i + 4, 2).unwrap_or(0);
            sign * (oh * 60 + om)
        }
        _ => return None,
    };
    // Jours depuis l'époque (algorithme de Howard Hinnant).
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(((days * 86_400 + h * 3600 + mi * 60 + se - offset_min * 60) * 1000) + frac_ms)
}

/// Rôles d'un modèle (AI-03).
pub fn roles(caps: &[String], template: &str) -> Vec<ModelRole> {
    let has = |c: &str| caps.iter().any(|x| x == c);
    let mut r = Vec::new();
    if has("completion") && !(has("embedding") && caps.len() == 1) {
        r.push(ModelRole::Chat);
    }
    if has("insert") || template.contains(".Suffix") {
        r.push(ModelRole::Fim);
    }
    if has("embedding") {
        r.push(ModelRole::Embedding);
    }
    if has("vision") {
        r.push(ModelRole::Vision);
    }
    r
}

/// Dernier événement d'un flux de chat.
#[derive(Debug, Clone, PartialEq)]
pub enum ChatEnd {
    Done {
        stats: ChatStats,
        done_reason: Option<String>,
    },
    Error(IpcError),
}

fn ns_to_ms(v: &Value) -> u64 {
    v.as_u64().map(|n| n / 1_000_000).unwrap_or(0)
}

pub fn stats_from(v: &Value, first_token_ms: Option<u64>) -> ChatStats {
    let eval_tokens = v["eval_count"].as_u64().unwrap_or(0);
    let eval_ns = v["eval_duration"].as_u64().unwrap_or(0);
    ChatStats {
        prompt_tokens: v["prompt_eval_count"].as_u64().unwrap_or(0),
        eval_tokens,
        load_ms: ns_to_ms(&v["load_duration"]),
        prompt_eval_ms: ns_to_ms(&v["prompt_eval_duration"]),
        eval_ms: ns_to_ms(&v["eval_duration"]),
        total_ms: ns_to_ms(&v["total_duration"]),
        first_token_ms,
        tokens_per_second: if eval_ns > 0 {
            Some(eval_tokens as f64 / (eval_ns as f64 / 1e9))
        } else {
            None
        },
    }
}

pub const CONTEXT_EXCEEDED: &str = "La génération s'est arrêtée : contexte dépassé";

fn context_message(num_ctx: u32) -> String {
    let n = num_ctx.to_string();
    let mut grouped = String::new();
    for (i, c) in n.chars().enumerate() {
        if i > 0 && (n.len() - i).is_multiple_of(3) {
            grouped.push('\u{202F}');
        }
        grouped.push(c);
    }
    format!(
        "{CONTEXT_EXCEEDED} ({grouped} jetons). Retirez des éléments de contexte ou augmentez num_ctx."
    )
}

impl OllamaClient {
    pub fn new(http: reqwest::Client, host: &str) -> Self {
        Self {
            http,
            host: host.trim_end_matches('/').to_string(),
        }
    }

    fn url(&self, p: &str) -> String {
        format!("{}{p}", self.host)
    }

    pub async fn version(&self) -> Result<String, IpcError> {
        let r = self
            .http
            .get(self.url("/api/version"))
            .timeout(PROBE_TIMEOUT)
            .send()
            .await
            .map_err(|e| net_err(&self.host, e))?;
        if !r.status().is_success() {
            return Err(offline(&self.host));
        }
        let v: Value = r.json().await.map_err(|e| net_err(&self.host, e))?;
        Ok(v["version"].as_str().unwrap_or("").to_string())
    }

    pub async fn tags(&self) -> Result<Vec<TagModel>, IpcError> {
        let r = self
            .http
            .get(self.url("/api/tags"))
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| net_err(&self.host, e))?;
        if !r.status().is_success() {
            return Err(IpcError::new(
                ErrorCode::Network,
                format!("Ollama /api/tags : HTTP {}", r.status()),
            ));
        }
        let t: TagsResp = r.json().await.map_err(|e| net_err(&self.host, e))?;
        Ok(t.models)
    }

    pub async fn show(&self, model: &str) -> Result<ShowInfo, IpcError> {
        let r = self
            .http
            .post(self.url("/api/show"))
            .json(&json!({ "model": model }))
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|e| net_err(&self.host, e))?;
        if r.status().as_u16() == 404 {
            return Err(IpcError::new(
                ErrorCode::ModelNotFound,
                format!("Modèle {model} introuvable."),
            ));
        }
        let v: Value = r.json().await.map_err(|e| net_err(&self.host, e))?;
        let caps = v["capabilities"]
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|x| x.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        let template = v["template"].as_str().unwrap_or("").to_string();
        let context_length = v["model_info"].as_object().and_then(|m| {
            m.iter()
                .find(|(k, _)| k.ends_with(".context_length"))
                .and_then(|(_, v)| v.as_u64())
        });
        Ok(ShowInfo {
            capabilities: caps,
            template,
            context_length,
        })
    }

    pub async fn ps(&self) -> Result<Vec<LoadedModel>, IpcError> {
        let r = self
            .http
            .get(self.url("/api/ps"))
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|e| net_err(&self.host, e))?;
        let p: PsResp = r.json().await.map_err(|e| net_err(&self.host, e))?;
        Ok(p.models
            .into_iter()
            .map(|m| LoadedModel {
                name: m.name,
                size_bytes: m.size,
                size_vram_bytes: m.size_vram,
                expires_at_ms: m.expires_at.as_deref().and_then(parse_rfc3339_ms),
            })
            .collect())
    }

    /// Calcule un embedding pour `input` via le modèle `model`. Palier 2
    /// tranche E : utilise `/api/embed` (format JSON moderne, Ollama 0.1.26+).
    /// Retourne le vecteur brut. L'appelant vérifie la dimension attendue.
    pub async fn embed(
        &self,
        model: &str,
        input: &str,
        cancel: &tokio_util::sync::CancellationToken,
    ) -> Result<Vec<f32>, IpcError> {
        #[derive(serde::Deserialize)]
        struct Resp {
            #[serde(default)]
            embeddings: Vec<Vec<f32>>,
            // Fallback pour Ollama ancien `/api/embeddings` qui renvoie un seul
            // vecteur sous la clé `embedding`. On accepte les deux au cas où un
            // reverse-proxy ou un fork renvoie ce format.
            #[serde(default)]
            embedding: Vec<f32>,
        }
        let body = serde_json::json!({ "model": model, "input": input });
        let send = self
            .http
            .post(self.url("/api/embed"))
            .timeout(Duration::from_secs(60))
            .json(&body)
            .send();
        let r = tokio::select! {
            _ = cancel.cancelled() => return Err(IpcError::cancelled()),
            r = send => r.map_err(|e| net_err(&self.host, e))?,
        };
        let status = r.status();
        if !status.is_success() {
            let body = r.text().await.unwrap_or_default();
            return Err(IpcError::new(
                match status.as_u16() {
                    401 | 403 => ErrorCode::Restricted,
                    404 => ErrorCode::ModelNotFound,
                    408 | 504 => ErrorCode::Timeout,
                    _ => ErrorCode::Network,
                },
                format!(
                    "Ollama embed {}: {}",
                    status.as_u16(),
                    body.chars().take(240).collect::<String>()
                ),
            ));
        }
        let parsed: Resp = r.json().await.map_err(|e| net_err(&self.host, e))?;
        if !parsed.embeddings.is_empty() {
            return Ok(parsed.embeddings.into_iter().next().unwrap_or_default());
        }
        if !parsed.embedding.is_empty() {
            return Ok(parsed.embedding);
        }
        Err(IpcError::new(
            ErrorCode::Network,
            "Ollama embed : réponse vide (ni `embeddings` ni `embedding`).".to_string(),
        ))
    }

    /// Flux `/api/chat`. `on_delta(content, thinking)` reçoit chaque morceau
    /// (la coalescence de 16 ms est faite par l'appelant).
    pub async fn chat_stream(
        &self,
        req: &ChatStartReq,
        keep_alive: &str,
        cancel: &CancellationToken,
        mut on_delta: impl FnMut(&str, Option<&str>),
    ) -> ChatEnd {
        let mut options = serde_json::Map::new();
        options.insert("num_ctx".into(), json!(req.options.num_ctx));
        options.insert("temperature".into(), json!(req.options.temperature));
        if let Some(v) = req.options.top_p {
            options.insert("top_p".into(), json!(v));
        }
        if let Some(v) = req.options.num_predict {
            options.insert("num_predict".into(), json!(v));
        }
        if let Some(v) = req.options.seed {
            options.insert("seed".into(), json!(v));
        }
        if let Some(v) = &req.options.stop {
            options.insert("stop".into(), json!(v));
        }
        let mut body = json!({
            "model": req.model,
            "messages": req.messages,
            "stream": true,
            "options": options,
            "keep_alive": req.keep_alive.clone().unwrap_or_else(|| keep_alive.to_string()),
        });
        if let Some(f) = &req.format {
            body["format"] = f.clone();
        }
        if let Some(t) = req.think {
            body["think"] = json!(t);
        }
        let started = Instant::now();
        let send = self.http.post(self.url("/api/chat")).json(&body).send();
        let resp = tokio::select! {
            r = send => r,
            _ = cancel.cancelled() => return ChatEnd::Error(IpcError::new(ErrorCode::Cancelled, "Génération arrêtée.")),
        };
        let resp = match resp {
            Ok(r) => r,
            Err(e) => return ChatEnd::Error(net_err(&self.host, e)),
        };
        let status = resp.status();
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            let msg = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v["error"].as_str().map(String::from))
                .unwrap_or(text);
            let lower = msg.to_lowercase();
            if status.as_u16() == 404 || lower.contains("not found") {
                return ChatEnd::Error(IpcError::new(
                    ErrorCode::ModelNotFound,
                    format!(
                        "Modèle {} introuvable. Téléchargez-le ou choisissez un autre modèle.",
                        req.model
                    ),
                ));
            }
            if lower.contains("context") {
                return ChatEnd::Error(IpcError::new(
                    ErrorCode::InvalidArgument,
                    context_message(req.options.num_ctx),
                ));
            }
            return ChatEnd::Error(IpcError::new(
                ErrorCode::Network,
                format!("Ollama a renvoyé une erreur ({status}) : {msg}"),
            ));
        }
        let mut stream = resp.bytes_stream();
        let mut nd = NdjsonReader::new();
        let mut first: Option<u64> = None;
        loop {
            let next = tokio::select! {
                n = stream.next() => n,
                _ = cancel.cancelled() => return ChatEnd::Error(IpcError::new(ErrorCode::Cancelled, "Génération arrêtée.")),
            };
            let values = match next {
                Some(Ok(b)) => nd.push(&b),
                Some(Err(e)) => {
                    return ChatEnd::Error(IpcError::new(
                        ErrorCode::Network,
                        format!("Connexion à Ollama interrompue pendant la génération : {e}"),
                    ));
                }
                None => match nd.finish() {
                    Some(v) => vec![v],
                    None => {
                        return ChatEnd::Error(IpcError::new(
                            ErrorCode::Network,
                            "Le flux d'Ollama s'est terminé sans réponse finale.",
                        ));
                    }
                },
            };
            for v in values {
                if let Some(err) = v["error"].as_str() {
                    let code = if err.to_lowercase().contains("context") {
                        ErrorCode::InvalidArgument
                    } else {
                        ErrorCode::Network
                    };
                    let msg = if code == ErrorCode::InvalidArgument {
                        context_message(req.options.num_ctx)
                    } else {
                        format!("Ollama : {err}")
                    };
                    return ChatEnd::Error(IpcError::new(code, msg));
                }
                let content = v["message"]["content"].as_str().unwrap_or("");
                let thinking = v["message"]["thinking"].as_str().filter(|t| !t.is_empty());
                if !content.is_empty() || thinking.is_some() {
                    if first.is_none() {
                        first = Some(started.elapsed().as_millis() as u64);
                    }
                    on_delta(content, thinking);
                }
                if v["done"].as_bool() == Some(true) {
                    let reason = v["done_reason"].as_str().map(String::from);
                    if reason.as_deref() == Some("length") && req.options.num_predict.is_none() {
                        return ChatEnd::Error(IpcError::new(
                            ErrorCode::InvalidArgument,
                            context_message(req.options.num_ctx),
                        ));
                    }
                    return ChatEnd::Done {
                        stats: stats_from(&v, first),
                        done_reason: reason,
                    };
                }
            }
        }
    }

    /// Flux `/api/pull`. `on_progress(status, completed, total)`.
    pub async fn pull(
        &self,
        model: &str,
        cancel: &CancellationToken,
        mut on_progress: impl FnMut(&str, Option<u64>, Option<u64>),
    ) -> Result<(), IpcError> {
        let send = self
            .http
            .post(self.url("/api/pull"))
            .json(&json!({ "model": model, "stream": true }))
            .send();
        let resp = tokio::select! {
            r = send => r.map_err(|e| net_err(&self.host, e))?,
            _ = cancel.cancelled() => return Err(IpcError::cancelled()),
        };
        if !resp.status().is_success() {
            let t = resp.text().await.unwrap_or_default();
            return Err(IpcError::new(
                ErrorCode::Network,
                format!("Téléchargement de {model} impossible : {t}"),
            ));
        }
        let mut stream = resp.bytes_stream();
        let mut nd = NdjsonReader::new();
        loop {
            let next = tokio::select! {
                n = stream.next() => n,
                _ = cancel.cancelled() => return Err(IpcError::cancelled()),
            };
            let ended = next.is_none();
            let values: Vec<Value> = match next {
                Some(Ok(b)) => nd.push(&b),
                Some(Err(e)) => {
                    return Err(IpcError::new(
                        ErrorCode::Network,
                        format!("Téléchargement interrompu : {e}"),
                    ));
                }
                None => nd.finish().into_iter().collect(),
            };
            for v in &values {
                if let Some(e) = v["error"].as_str() {
                    let code = if e.contains("not found") || e.contains("does not exist") {
                        ErrorCode::ModelNotFound
                    } else {
                        ErrorCode::Network
                    };
                    return Err(IpcError::new(
                        code,
                        format!("Téléchargement de {model} impossible : {e}"),
                    ));
                }
                let status = v["status"].as_str().unwrap_or("");
                on_progress(status, v["completed"].as_u64(), v["total"].as_u64());
                if status == "success" {
                    return Ok(());
                }
            }
            if ended {
                return Err(IpcError::new(
                    ErrorCode::Network,
                    "Téléchargement terminé sans confirmation d'Ollama.",
                ));
            }
        }
    }

    /// Point d'extension FIM (v1, 3.7) : flux `/api/generate` avec `suffix`.
    pub async fn generate_stream(
        &self,
        req: &GenerateReq,
        cancel: CancellationToken,
        mut on_delta: impl FnMut(&str),
    ) -> Result<ChatStats, IpcError> {
        let mut body = json!({ "model": req.model, "prompt": req.prompt, "stream": true, "raw": req.raw, "options": req.options });
        if let Some(s) = &req.suffix {
            body["suffix"] = json!(s);
        }
        let started = Instant::now();
        let resp = tokio::select! {
            r = self.http.post(self.url("/api/generate")).json(&body).send() => r.map_err(|e| net_err(&self.host, e))?,
            _ = cancel.cancelled() => return Err(IpcError::cancelled()),
        };
        if !resp.status().is_success() {
            return Err(IpcError::new(
                ErrorCode::Network,
                format!("Ollama /api/generate : HTTP {}", resp.status()),
            ));
        }
        let mut stream = resp.bytes_stream();
        let mut nd = NdjsonReader::new();
        let mut first = None;
        loop {
            let next = tokio::select! {
                n = stream.next() => n,
                _ = cancel.cancelled() => return Err(IpcError::cancelled()),
            };
            let values = match next {
                Some(Ok(b)) => nd.push(&b),
                Some(Err(e)) => return Err(IpcError::new(ErrorCode::Network, e.to_string())),
                None => {
                    return Err(IpcError::new(
                        ErrorCode::Network,
                        "Flux /api/generate incomplet.",
                    ));
                }
            };
            for v in values {
                if let Some(t) = v["response"].as_str()
                    && !t.is_empty()
                {
                    first.get_or_insert(started.elapsed().as_millis() as u64);
                    on_delta(t);
                }
                if v["done"].as_bool() == Some(true) {
                    return Ok(stats_from(&v, first));
                }
            }
        }
    }
}

/// Requête FIM (v1).
#[derive(Debug, Clone)]
pub struct GenerateReq {
    pub model: String,
    pub prompt: String,
    pub suffix: Option<String>,
    pub raw: bool,
    pub options: Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ndjson_multibyte_character_split_across_two_chunks() {
        // Bogue c : une espace insécable (C2 A0), « À » (C3 80) et « € » (E2 82 AC) coupés entre deux
        // blocs TCP doivent être recollés avant le décodage, jamais décodés séparément.
        let line = "{\"message\":{\"content\":\"{À\u{a0}\\\\qty 12\u{a0}€\"}}\n";
        let bytes = line.as_bytes();
        for cut in 1..bytes.len() {
            let mut r = NdjsonReader::new();
            let mut v = r.push(&bytes[..cut]);
            v.extend(r.push(&bytes[cut..]));
            assert_eq!(v.len(), 1, "coupure à l'octet {cut}");
            assert_eq!(
                v[0]["message"]["content"], "{À\u{a0}\\qty 12\u{a0}€",
                "coupure à l'octet {cut}"
            );
        }
    }

    #[test]
    fn ndjson_oversized_line_dropped() {
        // Une ligne sans `\n` plus longue que la limite est jetée, comme une ligne
        // mal formée, et le flux reprend à la ligne suivante (M-3).
        let mut r = NdjsonReader::with_max(64);
        assert_eq!(r.push(b"{\"a\":1}\n{\"big\":\"").len(), 1);
        for _ in 0..1000 {
            assert!(r.push(&[b'x'; 50]).is_empty());
            assert!(r.buf.len() <= 64);
        }
        let v = r.push("\"}\n{\"b\":\"é".as_bytes());
        assert!(v.is_empty());
        let v = r.push(b"\"}\n");
        assert_eq!(v.len(), 1);
        assert_eq!(v[0]["b"], "é");
        // Ligne trop longue reçue d'un bloc : jetée aussi.
        let long = format!("{{\"c\":\"{}\"}}\n{{\"d\":2}}\n", "y".repeat(100));
        let v = r.push(long.as_bytes());
        assert_eq!(v.len(), 1);
        assert_eq!(v[0]["d"], 2);
        // Ligne trop longue en fin de flux : pas de valeur finale.
        r.push(&[b'z'; 100]);
        assert!(r.finish().is_none());
        assert!(r.push(b"{\"e\":3}\n").len() == 1);
    }

    #[test]
    fn ndjson_split_across_chunks() {
        let mut r = NdjsonReader::new();
        assert!(r.push(b"{\"a\":1}\n{\"b\"").len() == 1);
        let v = r.push(b":2}\n\n");
        assert_eq!(v[0]["b"], 2);
        assert!(r.finish().is_none());
    }

    #[test]
    fn rfc3339() {
        assert_eq!(parse_rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_rfc3339_ms("2026-11-08T18:30:00.123456789+01:00"),
            Some(1_794_159_000_123)
        );
        assert_eq!(parse_rfc3339_ms("bad"), None);
    }

    #[test]
    fn role_detection() {
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(
            roles(&s(&["completion", "tools"]), ""),
            vec![ModelRole::Chat]
        );
        assert_eq!(
            roles(&s(&["completion", "insert"]), ""),
            vec![ModelRole::Chat, ModelRole::Fim]
        );
        assert_eq!(
            roles(&s(&["completion"]), "{{ .Prompt }}{{ .Suffix }}"),
            vec![ModelRole::Chat, ModelRole::Fim]
        );
        assert_eq!(roles(&s(&["embedding"]), ""), vec![ModelRole::Embedding]);
        assert_eq!(
            roles(&s(&["completion", "vision"]), ""),
            vec![ModelRole::Chat, ModelRole::Vision]
        );
    }

    #[test]
    fn stats() {
        let v = json!({"prompt_eval_count": 100, "eval_count": 50, "eval_duration": 1_000_000_000u64, "load_duration": 2_000_000u64, "total_duration": 3_500_000_000u64});
        let s = stats_from(&v, Some(42));
        assert_eq!(
            (
                s.prompt_tokens,
                s.eval_tokens,
                s.load_ms,
                s.total_ms,
                s.first_token_ms
            ),
            (100, 50, 2, 3500, Some(42))
        );
        assert_eq!(s.tokens_per_second, Some(50.0));
        assert_eq!(
            context_message(16384),
            "La génération s'est arrêtée : contexte dépassé (16\u{202F}384 jetons). Retirez des éléments de contexte ou augmentez num_ctx."
        );
    }
}
