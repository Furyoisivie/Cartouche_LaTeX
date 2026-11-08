// SPDX-License-Identifier: GPL-3.0-or-later
//! SyncTeX : index natif chargé après chaque compilation réussie (deux
//! `buildId` servis), repli sur le binaire `synctex` (SYN-06), mesure de
//! latence (SYN-10), `stale` (SYN-11).

pub mod cli;

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use parking_lot::Mutex;

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::types::*;

pub struct Loaded {
    pub build_id: String,
    pub index: Option<Arc<synctex::SynctexIndex>>,
    pub pdf: PathBuf,
    pub synctex_file: Option<PathBuf>,
    /// Dossier de compilation (dossier de la racine).
    pub base_dir: PathBuf,
}

#[derive(Default)]
pub struct SynctexService {
    loaded: Mutex<VecDeque<Arc<Loaded>>>,
    forward_ms: Mutex<VecDeque<f64>>,
    inverse_ms: Mutex<VecDeque<f64>>,
    last_backend: Mutex<Option<SynctexBackend>>,
    reason: Mutex<Option<String>>,
}

pub const LATENCY_WINDOW: usize = 20;

fn median(v: &VecDeque<f64>) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s: Vec<f64> = v.iter().copied().collect();
    s.sort_by(f64::total_cmp);
    Some(s[s.len() / 2])
}

/// Fichier SyncTeX à côté du PDF (`.synctex(busy)` ignoré).
pub fn synctex_path(pdf: &Path) -> Option<PathBuf> {
    let gz = pdf.with_extension("synctex.gz");
    if gz.is_file() {
        return Some(gz);
    }
    let plain = pdf.with_extension("synctex");
    plain.is_file().then_some(plain)
}

impl SynctexService {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Charge l'index de `build_id` (appelé après une compilation ou `pdf_open_existing`).
    pub fn load(&self, build_id: &str, pdf: &Path, base_dir: &Path, backend: &str) {
        let file = synctex_path(pdf);
        let mut index = None;
        let mut reason = None;
        if backend != "cli" {
            match &file {
                Some(f) => match std::fs::read(f) {
                    Ok(bytes) => {
                        let opts = synctex::ReadOptions { base_dir: Some(base_dir.to_string_lossy().into_owned()), case_insensitive: cfg!(windows) };
                        match synctex::parse_bytes(&bytes, &opts) {
                            Ok(i) => index = Some(Arc::new(i)),
                            Err(e) => reason = Some(format!("Index SyncTeX illisible ({e}) : repli sur le binaire synctex.")),
                        }
                    }
                    Err(e) => reason = Some(format!("Lecture du fichier SyncTeX impossible : {e}")),
                },
                None => reason = Some("SyncTeX indisponible : compilez avec -synctex=1 (la recette par défaut le fait).".into()),
            }
        }
        *self.reason.lock() = reason;
        let mut l = self.loaded.lock();
        l.push_back(Arc::new(Loaded {
            build_id: build_id.to_string(),
            index,
            pdf: pdf.to_path_buf(),
            synctex_file: file,
            base_dir: base_dir.to_path_buf(),
        }));
        while l.len() > 2 {
            l.pop_front();
        }
    }

    pub fn clear(&self) {
        self.loaded.lock().clear();
        *self.reason.lock() = None;
    }

    fn current(&self) -> Option<Arc<Loaded>> {
        self.loaded.lock().back().cloned()
    }

    fn by_build(&self, id: &str) -> Option<Arc<Loaded>> {
        self.loaded
            .lock()
            .iter()
            .find(|l| l.build_id == id)
            .cloned()
    }

    fn record(&self, forward: bool, ms: f64, backend: SynctexBackend) {
        let q = if forward {
            &self.forward_ms
        } else {
            &self.inverse_ms
        };
        let mut q = q.lock();
        q.push_back(ms);
        while q.len() > LATENCY_WINDOW {
            q.pop_front();
        }
        *self.last_backend.lock() = Some(backend);
    }

    pub fn metrics(&self) -> SynctexMetrics {
        SynctexMetrics {
            median_forward_ms: median(&self.forward_ms.lock()),
            median_inverse_ms: median(&self.inverse_ms.lock()),
            backend: *self.last_backend.lock(),
        }
    }

    pub fn status(&self, cli_available: bool) -> SynctexStatus {
        let cur = self.current();
        let all: VecDeque<f64> = self
            .forward_ms
            .lock()
            .iter()
            .chain(self.inverse_ms.lock().iter())
            .copied()
            .collect();
        match cur {
            Some(c) => {
                let backend = if c.index.is_some() {
                    Some(SynctexBackend::Native)
                } else if cli_available && c.synctex_file.is_some() {
                    Some(SynctexBackend::Cli)
                } else {
                    None
                };
                SynctexStatus {
                    available: backend.is_some(),
                    backend,
                    build_id: Some(c.build_id.clone()),
                    median_query_ms: median(&all),
                    reason: self.reason.lock().clone(),
                }
            }
            None => SynctexStatus {
                available: false,
                backend: None,
                build_id: None,
                median_query_ms: None,
                reason: Some("Pas encore de PDF compilé.".into()),
            },
        }
    }

    /// Requête avant. `abs` : chemin absolu du fichier source.
    pub async fn forward(
        &self,
        abs: &Path,
        line: u32,
        column: Option<u32>,
        cli: Option<&Path>,
    ) -> Result<SyncForwardResult, IpcError> {
        let cur = self
            .current()
            .ok_or_else(|| IpcError::unavailable("SyncTeX indisponible : aucun PDF compilé."))?;
        let t = Instant::now();
        if let Some(idx) = &cur.index {
            let path = synctex::normalize_path(None, &abs.to_string_lossy(), cfg!(windows));
            let r = idx.forward(&path, line, cfg!(windows));
            self.record(
                true,
                t.elapsed().as_secs_f64() * 1000.0,
                SynctexBackend::Native,
            );
            return Ok(SyncForwardResult {
                build_id: cur.build_id.clone(),
                rects: r.rects.into_iter().map(to_rect).collect(),
            });
        }
        let Some(cli) = cli else {
            return Err(IpcError::unavailable(
                self.reason
                    .lock()
                    .clone()
                    .unwrap_or_else(|| "SyncTeX indisponible.".into()),
            ));
        };
        let rects = cli::view(cli, &cur.pdf, abs, line, column.unwrap_or(0), &cur.base_dir).await?;
        self.record(
            true,
            t.elapsed().as_secs_f64() * 1000.0,
            SynctexBackend::Cli,
        );
        Ok(SyncForwardResult {
            build_id: cur.build_id.clone(),
            rects,
        })
    }

    /// Requête inverse. Renvoie le chemin absolu du fichier source trouvé.
    pub async fn inverse(
        &self,
        build_id: &str,
        page: u32,
        x: f64,
        y: f64,
        cli: Option<&Path>,
    ) -> Result<Option<(PathBuf, u32, Option<u32>)>, IpcError> {
        let l = self.by_build(build_id).ok_or_else(|| {
            IpcError::new(
                ErrorCode::Stale,
                "Le PDF affiché n'est plus le plus récent : la requête doit être refaite.",
            )
        })?;
        let t = Instant::now();
        if let Some(idx) = &l.index {
            let hit = idx.inverse(page, x, y);
            self.record(
                false,
                t.elapsed().as_secs_f64() * 1000.0,
                SynctexBackend::Native,
            );
            return Ok(hit.map(|h| {
                // Chemin d'origine (casse conservée) plutôt que la version normalisée en minuscules.
                let raw = idx
                    .input_by_tag(h.tag)
                    .map(|i| i.raw.clone())
                    .unwrap_or(h.path.clone());
                let p = PathBuf::from(synctex::normalize_path(
                    Some(&l.base_dir.to_string_lossy()),
                    &raw,
                    false,
                ));
                (p, h.line, h.column)
            }));
        }
        let Some(cli) = cli else {
            return Err(IpcError::unavailable("SyncTeX indisponible."));
        };
        let r = cli::edit(cli, &l.pdf, page, x, y, &l.base_dir).await?;
        self.record(
            false,
            t.elapsed().as_secs_f64() * 1000.0,
            SynctexBackend::Cli,
        );
        Ok(r)
    }
}

fn to_rect(r: synctex::Rect) -> PdfRect {
    PdfRect {
        page: r.page,
        x: r.x,
        y: r.y,
        width: r.width,
        height: r.height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &[u8] = b"SyncTeX Version:1\nInput:1:./main.tex\nOutput:pdf\nMagnification:1000\nUnit:1\nX Offset:0\nY Offset:0\nContent:\n{1\n[1,1:0,0:6578176,6578176,0\n(1,5:657817,1315635:3289088,65781,0\n)\n]\n}1\nPostamble:\n";

    #[tokio::test]
    async fn native_and_stale() {
        let d = tempfile::tempdir().unwrap();
        let base = dunce::canonicalize(d.path()).unwrap();
        let out = base.join(".build");
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(out.join("main.pdf"), "%PDF").unwrap();
        std::fs::write(out.join("main.synctex"), SAMPLE).unwrap();
        let s = SynctexService::new();
        assert_eq!(
            s.forward(&base.join("main.tex"), 5, None, None)
                .await
                .unwrap_err()
                .code,
            ErrorCode::Unavailable
        );
        s.load("b1", &out.join("main.pdf"), &base, "auto");
        let r = s
            .forward(&base.join("main.tex"), 5, None, None)
            .await
            .unwrap();
        assert_eq!(r.build_id, "b1");
        assert_eq!(r.rects.len(), 1);
        assert!((r.rects[0].x - 10.0).abs() < 0.01 && (r.rects[0].y - 19.0).abs() < 0.01);
        let (p, line, _) = s.inverse("b1", 1, 20.0, 19.5, None).await.unwrap().unwrap();
        assert_eq!((p, line), (base.join("main.tex"), 5));
        s.load("b2", &out.join("main.pdf"), &base, "auto");
        s.load("b3", &out.join("main.pdf"), &base, "auto");
        assert_eq!(
            s.inverse("b1", 1, 20.0, 19.5, None).await.unwrap_err().code,
            ErrorCode::Stale
        );
        assert!(s.inverse("b2", 1, 20.0, 19.5, None).await.is_ok());
        let st = s.status(false);
        assert_eq!(
            (st.available, st.backend, st.build_id.as_deref()),
            (true, Some(SynctexBackend::Native), Some("b3"))
        );
        assert!(st.median_query_ms.unwrap() < 10.0);
        // Sans fichier SyncTeX.
        std::fs::remove_file(out.join("main.synctex")).unwrap();
        s.load("b4", &out.join("main.pdf"), &base, "auto");
        let st = s.status(true);
        assert!(!st.available);
        assert!(st.reason.unwrap().contains("-synctex=1"));
    }
}
