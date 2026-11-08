// SPDX-License-Identifier: GPL-3.0-or-later
//! Cache des PDF servis au webview (3.4.7) : les deux derniers `buildId` en mémoire.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bytes::Bytes;
use parking_lot::Mutex;

use crate::ipc::types::PdfDocumentRef;

#[derive(Clone)]
pub struct CachedPdf {
    pub build_id: String,
    pub bytes: Bytes,
    pub path: PathBuf,
    pub mtime_ms: i64,
}

#[derive(Default)]
pub struct PdfCache {
    entries: Mutex<Vec<CachedPdf>>,
}

/// URL vue par le webview (Windows avec `useHttpsScheme` : https://cartouche.localhost).
pub fn url_for(build_id: &str) -> String {
    if cfg!(windows) {
        format!("https://cartouche.localhost/pdf/{build_id}")
    } else {
        format!("cartouche://localhost/pdf/{build_id}")
    }
}

impl PdfCache {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Lit le PDF en mémoire sous un nouveau `buildId` ; garde les deux derniers.
    pub fn load(&self, path: &Path, stale: bool) -> std::io::Result<PdfDocumentRef> {
        let bytes = std::fs::read(path)?;
        let meta = std::fs::metadata(path)?;
        let mtime_ms = crate::files::mtime_ms(&meta);
        let build_id = uuid::Uuid::new_v4().to_string();
        let size = bytes.len() as u64;
        let mut e = self.entries.lock();
        e.push(CachedPdf {
            build_id: build_id.clone(),
            bytes: Bytes::from(bytes),
            path: path.to_path_buf(),
            mtime_ms,
        });
        while e.len() > 2 {
            e.remove(0);
        }
        Ok(PdfDocumentRef {
            url: url_for(&build_id),
            build_id,
            pdf_abs: crate::files::paths::display_abs(path),
            size_bytes: size,
            mtime_ms,
            stale,
        })
    }

    pub fn get(&self, build_id: &str) -> Option<CachedPdf> {
        self.entries
            .lock()
            .iter()
            .find(|c| c.build_id == build_id)
            .cloned()
    }

    pub fn current_id(&self) -> Option<String> {
        self.entries.lock().last().map(|c| c.build_id.clone())
    }

    pub fn previous_id(&self) -> Option<String> {
        let e = self.entries.lock();
        if e.len() >= 2 {
            Some(e[e.len() - 2].build_id.clone())
        } else {
            None
        }
    }

    pub fn clear(&self) {
        self.entries.lock().clear();
    }
}

/// Réponse HTTP minimale (indépendante de Tauri, testable).
#[derive(Debug, Clone, PartialEq)]
pub struct HttpResponse {
    pub status: u16,
    pub headers: Vec<(&'static str, String)>,
    pub body: Bytes,
}

fn parse_range(h: &str, len: u64) -> Option<(u64, u64)> {
    let spec = h.trim().strip_prefix("bytes=")?;
    let first = spec.split(',').next()?.trim();
    let (a, b) = first.split_once('-')?;
    if len == 0 {
        return None;
    }
    let (start, end) = if a.is_empty() {
        let n: u64 = b.parse().ok()?;
        (len.saturating_sub(n), len - 1)
    } else {
        let s: u64 = a.parse().ok()?;
        let e: u64 = if b.is_empty() {
            len - 1
        } else {
            b.parse::<u64>().ok()?.min(len - 1)
        };
        (s, e)
    };
    (start <= end && start < len).then_some((start, end))
}

/// Traite `GET /pdf/<buildId>` avec prise en charge de `Range` (206).
pub fn handle(cache: &PdfCache, method: &str, path: &str, range: Option<&str>) -> HttpResponse {
    let not_found = || HttpResponse {
        status: 404,
        headers: vec![("Content-Type", "text/plain".into())],
        body: Bytes::from_static(b"not found"),
    };
    if method == "OPTIONS" {
        return HttpResponse {
            status: 204,
            headers: vec![
                ("Access-Control-Allow-Origin", "*".into()),
                ("Access-Control-Allow-Headers", "Range".into()),
            ],
            body: Bytes::new(),
        };
    }
    let Some(id) = path.trim_start_matches('/').strip_prefix("pdf/") else {
        return not_found();
    };
    let id = id.split(['?', '#']).next().unwrap_or("");
    let Some(pdf) = cache.get(id) else {
        return not_found();
    };
    let len = pdf.bytes.len() as u64;
    let mut headers = vec![
        ("Content-Type", "application/pdf".to_string()),
        ("Cache-Control", "no-store".to_string()),
        ("Accept-Ranges", "bytes".to_string()),
        ("Access-Control-Allow-Origin", "*".to_string()),
        (
            "Access-Control-Expose-Headers",
            "Accept-Ranges, Content-Range, Content-Length".to_string(),
        ),
    ];
    if let Some(r) = range {
        match parse_range(r, len) {
            Some((s, e)) => {
                headers.push(("Content-Range", format!("bytes {s}-{e}/{len}")));
                headers.push(("Content-Length", (e - s + 1).to_string()));
                let body = if method == "HEAD" {
                    Bytes::new()
                } else {
                    pdf.bytes.slice(s as usize..=e as usize)
                };
                return HttpResponse {
                    status: 206,
                    headers,
                    body,
                };
            }
            None => {
                return HttpResponse {
                    status: 416,
                    headers: vec![("Content-Range", format!("bytes */{len}"))],
                    body: Bytes::new(),
                };
            }
        }
    }
    headers.push(("Content-Length", len.to_string()));
    HttpResponse {
        status: 200,
        headers,
        body: if method == "HEAD" {
            Bytes::new()
        } else {
            pdf.bytes.clone()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_builds_and_ranges() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("main.pdf");
        std::fs::write(&p, b"%PDF-1.7 0123456789").unwrap();
        let c = PdfCache::default();
        let a = c.load(&p, false).unwrap();
        let b = c.load(&p, false).unwrap();
        let x = c.load(&p, true).unwrap();
        assert!(x.stale);
        assert_eq!(
            handle(&c, "GET", &format!("/pdf/{}", a.build_id), None).status,
            404
        );
        assert_eq!(
            handle(&c, "GET", &format!("/pdf/{}", b.build_id), None).status,
            200
        );
        let r = handle(&c, "GET", &format!("/pdf/{}", x.build_id), None);
        assert_eq!(r.body.as_ref(), b"%PDF-1.7 0123456789");
        assert!(r.headers.contains(&("Cache-Control", "no-store".into())));
        let r = handle(
            &c,
            "GET",
            &format!("/pdf/{}", x.build_id),
            Some("bytes=0-3"),
        );
        assert_eq!((r.status, r.body.as_ref()), (206, &b"%PDF"[..]));
        assert!(
            r.headers
                .contains(&("Content-Range", "bytes 0-3/19".into()))
        );
        let r = handle(&c, "GET", &format!("/pdf/{}", x.build_id), Some("bytes=-2"));
        assert_eq!(r.body.as_ref(), b"89");
        assert_eq!(
            handle(
                &c,
                "GET",
                &format!("/pdf/{}", x.build_id),
                Some("bytes=50-60")
            )
            .status,
            416
        );
        assert!(x.url.contains(&x.build_id));
        assert_eq!(c.previous_id(), Some(b.build_id));
    }
}
