// SPDX-License-Identifier: GPL-3.0-or-later
//! Surveillance du projet (FS-06, FS-07) : `notify` + `notify-debouncer-full`
//! (100 ms), filtrage, conversion en `FsChange`, marquage `external`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use notify::EventKind;
use notify::event::{ModifyKind, RenameMode};
use notify_debouncer_full::{
    DebounceEventResult, DebouncedEvent, Debouncer, RecommendedCache, new_debouncer,
};

use crate::files::selfwrites::SelfWrites;
use crate::ipc::types::*;

pub const DEBOUNCE: Duration = Duration::from_millis(100);
pub const MAX_BATCH: usize = 2000;

/// Dossiers toujours ignorés pour `fs://changed` (mais pas pour le PDF).
pub fn ignored(rel: &str, out_dir_rels: &[String]) -> bool {
    let first = rel.split('/').next().unwrap_or("");
    if matches!(first, ".git" | "node_modules") {
        return true;
    }
    if rel.starts_with(".cartouche/chats/") || rel == ".cartouche/chats" {
        return true;
    }
    if rel.ends_with(".cartouche-tmp")
        || rel
            .rsplit('/')
            .next()
            .is_some_and(|n| n.starts_with(".#") || n.ends_with('~'))
    {
        return true;
    }
    out_dir_rels
        .iter()
        .any(|o| rel == o || rel.starts_with(&format!("{o}/")))
}

/// Fichier qui déclenche une compilation externe (CMP-10).
pub fn is_compilable(rel: &str) -> bool {
    matches!(
        crate::files::role_of(rel, false),
        FileRole::Tex | FileRole::Bib | FileRole::Sty | FileRole::Cls | FileRole::Image
    )
}

/// Lot converti, prêt à émettre.
#[derive(Debug, Default)]
pub struct Batch {
    pub changes: Vec<FsChange>,
    /// Le PDF de sortie a changé (détection hors filtre).
    pub out_pdf_changed: bool,
    pub settings_changed: bool,
}

fn hash_of(p: &Path) -> Option<String> {
    let meta = std::fs::metadata(p).ok()?;
    if !meta.is_file() || meta.len() > crate::files::MAX_READ {
        return None;
    }
    std::fs::read(p)
        .ok()
        .map(|b| crate::files::textfile::hash_bytes(&b))
}

fn mtime_of(p: &Path) -> Option<i64> {
    std::fs::metadata(p)
        .ok()
        .map(|m| crate::files::mtime_ms(&m))
}

impl Batch {
    /// Fusionne un lot plus récent (le dernier état d'un chemin l'emporte).
    pub fn merge(&mut self, newer: Batch) {
        self.out_pdf_changed |= newer.out_pdf_changed;
        self.settings_changed |= newer.settings_changed;
        for c in newer.changes {
            match self.changes.iter().position(|x| x.rel == c.rel) {
                Some(i) => {
                    let prev = self.changes[i].kind;
                    if prev == FsChangeKind::Created && c.kind == FsChangeKind::Removed {
                        self.changes.remove(i);
                        continue;
                    }
                    let mut c = c;
                    if prev == FsChangeKind::Created && c.kind == FsChangeKind::Modified {
                        c.kind = FsChangeKind::Created;
                    }
                    // Une auto-écriture suivie d'une écriture externe reste externe.
                    c.external |= self.changes[i].external
                        && c.kind != FsChangeKind::Removed
                        && c.hash == self.changes[i].hash;
                    self.changes[i] = c;
                }
                None => self.changes.push(c),
            }
        }
    }
    pub fn is_empty(&self) -> bool {
        self.changes.is_empty() && !self.out_pdf_changed && !self.settings_changed
    }
}

/// Fichiers connus du projet : une création sur un fichier connu est une modification
/// (renommage atomique d'un fichier temporaire sur la cible, FS-07).
pub type Known = std::collections::HashSet<String>;

fn known_key(rel: &str) -> String {
    if cfg!(windows) {
        rel.to_lowercase()
    } else {
        rel.to_string()
    }
}

/// Inventaire initial des fichiers (hors dossiers ignorés).
pub fn scan_known(root: &Path, out_dir_rels: &[String]) -> Known {
    let mut k = Known::new();
    let walker = ignore::WalkBuilder::new(root)
        .hidden(false)
        .git_ignore(false)
        .ignore(false)
        .parents(false)
        .max_depth(Some(32))
        .build();
    for e in walker.flatten().take(50_000) {
        if let Some(rel) = crate::files::paths::to_rel(root, e.path())
            && !ignored(&rel, out_dir_rels)
        {
            k.insert(known_key(&rel));
        }
    }
    k
}

/// Met à jour l'inventaire et corrige les créations de fichiers déjà connus.
pub fn apply_known(known: &mut Known, batch: &mut Batch) {
    for c in &mut batch.changes {
        let key = known_key(&c.rel);
        match c.kind {
            FsChangeKind::Created => {
                if !known.insert(key) && c.entry_kind == EntryKind::File {
                    c.kind = FsChangeKind::Modified;
                }
            }
            FsChangeKind::Removed => {
                known.remove(&key);
                let prefix = format!("{key}/");
                known.retain(|k| !k.starts_with(&prefix));
            }
            FsChangeKind::Renamed => {
                if let Some(f) = &c.from_rel {
                    known.remove(&known_key(f));
                }
                known.insert(key);
            }
            FsChangeKind::Modified => {
                known.insert(key);
            }
        }
    }
}

/// Convertit les événements regroupés en `FsChange` (renommages atomiques vers `modified`).
pub fn convert(
    root: &Path,
    events: &[DebouncedEvent],
    out_dir_rels: &[String],
    selfw: &SelfWrites,
) -> Batch {
    let mut b = Batch::default();
    let mut seen: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    let mut push = |b: &mut Batch, c: FsChange| {
        if let Some(&i) = seen.get(&c.rel) {
            // Le dernier état l'emporte ; une création suivie d'une modification reste une création.
            let prev_kind = b.changes[i].kind;
            let mut c = c;
            if prev_kind == FsChangeKind::Created && c.kind == FsChangeKind::Modified {
                c.kind = FsChangeKind::Created;
            }
            if prev_kind == FsChangeKind::Created && c.kind == FsChangeKind::Removed {
                b.changes.remove(i);
                seen.remove(&c.rel);
                for v in seen.values_mut() {
                    if *v > i {
                        *v -= 1;
                    }
                }
                return;
            }
            b.changes[i] = c;
        } else {
            seen.insert(c.rel.clone(), b.changes.len());
            b.changes.push(c);
        }
    };
    let rel_of = |p: &Path| crate::files::paths::to_rel(root, p);
    for ev in events {
        let paths = &ev.event.paths;
        let kind = &ev.event.kind;
        // Renommage avec les deux chemins.
        if let EventKind::Modify(ModifyKind::Name(RenameMode::Both)) = kind
            && paths.len() == 2
        {
            let (from, to) = (&paths[0], &paths[1]);
            let (fr, tr) = (rel_of(from), rel_of(to));
            if let Some(tr) = &tr {
                if out_dir_rels
                    .iter()
                    .any(|o| tr.starts_with(&format!("{o}/")))
                    && tr.ends_with(".pdf")
                {
                    b.out_pdf_changed = true;
                }
                if tr == ".cartouche/settings.json" {
                    b.settings_changed = true;
                }
            }
            let from_tmp = fr.as_deref().is_none_or(|f| {
                f.ends_with(".cartouche-tmp")
                    || f.rsplit('/')
                        .next()
                        .is_some_and(|n| n.starts_with('.') && n.contains("tmp"))
                    || ignored(f, out_dir_rels)
            });
            match tr {
                Some(tr) if !ignored(&tr, out_dir_rels) => {
                    let is_dir = to.is_dir();
                    let hash = if is_dir { None } else { hash_of(to) };
                    let external = !selfw.is_self(&tr, hash.as_deref());
                    if from_tmp {
                        // Écriture temporaire puis renommage : `modified` de la cible (FS-07).
                        push(
                            &mut b,
                            FsChange {
                                rel: tr,
                                kind: FsChangeKind::Modified,
                                from_rel: None,
                                entry_kind: if is_dir {
                                    EntryKind::Dir
                                } else {
                                    EntryKind::File
                                },
                                external,
                                hash,
                                mtime_ms: mtime_of(to),
                            },
                        );
                    } else {
                        push(
                            &mut b,
                            FsChange {
                                rel: tr,
                                kind: FsChangeKind::Renamed,
                                from_rel: fr,
                                entry_kind: if is_dir {
                                    EntryKind::Dir
                                } else {
                                    EntryKind::File
                                },
                                external,
                                hash,
                                mtime_ms: mtime_of(to),
                            },
                        );
                    }
                }
                _ => {
                    if let Some(fr) = fr
                        && !ignored(&fr, out_dir_rels)
                    {
                        let external = !selfw.is_self(&fr, None);
                        push(
                            &mut b,
                            FsChange {
                                rel: fr,
                                kind: FsChangeKind::Removed,
                                from_rel: None,
                                entry_kind: EntryKind::File,
                                external,
                                hash: None,
                                mtime_ms: None,
                            },
                        );
                    }
                }
            }
            continue;
        }
        for p in paths {
            let Some(rel) = rel_of(p) else { continue };
            if out_dir_rels
                .iter()
                .any(|o| rel.starts_with(&format!("{o}/")))
                && rel.ends_with(".pdf")
            {
                b.out_pdf_changed = true;
            }
            if rel == ".cartouche/settings.json" {
                b.settings_changed = true;
            }
            if ignored(&rel, out_dir_rels) {
                continue;
            }
            let exists = p.exists();
            let ck = match kind {
                EventKind::Create(_) => {
                    if exists {
                        FsChangeKind::Created
                    } else {
                        continue;
                    }
                }
                EventKind::Remove(_) => {
                    if exists {
                        FsChangeKind::Modified
                    } else {
                        FsChangeKind::Removed
                    }
                }
                EventKind::Modify(ModifyKind::Name(_)) => {
                    if exists {
                        FsChangeKind::Modified
                    } else {
                        FsChangeKind::Removed
                    }
                }
                EventKind::Modify(ModifyKind::Metadata(_)) => continue,
                EventKind::Modify(_) | EventKind::Any | EventKind::Other => {
                    if exists {
                        FsChangeKind::Modified
                    } else {
                        FsChangeKind::Removed
                    }
                }
                EventKind::Access(_) => continue,
            };
            let is_dir = p.is_dir();
            if is_dir && ck == FsChangeKind::Modified {
                continue;
            }
            let hash = if ck == FsChangeKind::Removed || is_dir {
                None
            } else {
                hash_of(p)
            };
            let external = !selfw.is_self(&rel, hash.as_deref());
            push(
                &mut b,
                FsChange {
                    rel,
                    kind: ck,
                    from_rel: None,
                    entry_kind: if is_dir {
                        EntryKind::Dir
                    } else {
                        EntryKind::File
                    },
                    external,
                    hash,
                    mtime_ms: if ck == FsChangeKind::Removed {
                        None
                    } else {
                        mtime_of(p)
                    },
                },
            );
        }
    }
    b
}

pub type Watcher = Debouncer<notify::RecommendedWatcher, RecommendedCache>;

/// Lance la surveillance récursive de `root`. `on_batch` reçoit chaque lot
/// converti, au plus un lot toutes les 100 ms (FS-07).
pub fn watch(
    root: PathBuf,
    out_dir_rels: Arc<parking_lot::RwLock<Vec<String>>>,
    selfw: Arc<SelfWrites>,
    on_batch: impl Fn(Batch) + Send + 'static,
) -> notify::Result<Watcher> {
    let (tx, rx) = std::sync::mpsc::channel::<Batch>();
    let root2 = root.clone();
    let outs0 = out_dir_rels.read().clone();
    let mut known = scan_known(&root, &outs0);
    // Agrégateur : fusionne les lots et émet au plus toutes les 100 ms.
    std::thread::Builder::new()
        .name("cartouche-watch".into())
        .spawn(move || {
            let mut pending = Batch::default();
            let mut last_emit = std::time::Instant::now() - DEBOUNCE;
            loop {
                let wait = if pending.is_empty() {
                    Duration::from_secs(3600)
                } else {
                    DEBOUNCE.saturating_sub(last_emit.elapsed())
                };
                match rx.recv_timeout(wait) {
                    Ok(mut b) => {
                        apply_known(&mut known, &mut b);
                        pending.merge(b);
                    }
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if !pending.is_empty() && last_emit.elapsed() >= DEBOUNCE {
                    let batch = std::mem::take(&mut pending);
                    last_emit = std::time::Instant::now();
                    let Batch {
                        changes,
                        out_pdf_changed,
                        settings_changed,
                    } = batch;
                    if changes.is_empty() {
                        on_batch(Batch {
                            changes,
                            out_pdf_changed,
                            settings_changed,
                        });
                        continue;
                    }
                    let mut first = true;
                    for chunk in changes.chunks(MAX_BATCH) {
                        on_batch(Batch {
                            changes: chunk.to_vec(),
                            out_pdf_changed: first && out_pdf_changed,
                            settings_changed: first && settings_changed,
                        });
                        first = false;
                    }
                }
            }
        })
        .expect("thread de surveillance");
    let mut d = new_debouncer(DEBOUNCE, None, move |res: DebounceEventResult| match res {
        Ok(events) => {
            let outs = out_dir_rels.read().clone();
            let batch = convert(&root2, &events, &outs, &selfw);
            if !batch.is_empty() {
                let _ = tx.send(batch);
            }
        }
        Err(errs) => {
            for e in errs {
                tracing::warn!("surveillance : {e}");
            }
        }
    })?;
    d.watch(&root, notify::RecursiveMode::Recursive)?;
    Ok(d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use parking_lot::Mutex;

    #[test]
    fn filters() {
        let outs = vec![".build".to_string(), "sub/.build".to_string()];
        assert!(ignored(".git/HEAD", &outs));
        assert!(ignored(".build/main.pdf", &outs));
        assert!(ignored("sub/.build/x.aux", &outs));
        assert!(ignored(".cartouche/chats/a.jsonl", &outs));
        assert!(!ignored(".cartouche/settings.json", &outs));
        assert!(ignored("a/.main.tex.cartouche-tmp", &outs));
        assert!(!ignored("chap/a.tex", &outs));
        assert!(
            is_compilable("fig/a.PNG") && is_compilable("refs.bib") && !is_compilable("notes.txt")
        );
    }

    fn collect() -> (Arc<Mutex<Vec<Batch>>>, impl Fn(Batch) + Send + 'static) {
        let v: Arc<Mutex<Vec<Batch>>> = Arc::new(Mutex::new(vec![]));
        let v2 = v.clone();
        (v, move |b| v2.lock().push(b))
    }

    fn wait_for(v: &Arc<Mutex<Vec<Batch>>>, pred: impl Fn(&[Batch]) -> bool) -> bool {
        for _ in 0..300 {
            if pred(&v.lock()) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[test]
    fn external_vs_self_writes_and_atomic_rename() {
        let d = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(d.path()).unwrap();
        std::fs::create_dir_all(root.join(".build")).unwrap();
        std::fs::write(root.join("a.tex"), "v0").unwrap();
        let selfw = Arc::new(SelfWrites::new());
        let (v, cb) = collect();
        let _w = watch(
            root.clone(),
            Arc::new(parking_lot::RwLock::new(vec![".build".into()])),
            selfw.clone(),
            cb,
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(150));
        // Auto-écriture via le module fichiers.
        let req = WriteFileReq {
            rel: "a.tex".into(),
            text: "v1".into(),
            encoding: TextEncoding::Utf8,
            eol: Eol::Lf,
            expected_hash: None,
            force: false,
            create: false,
        };
        crate::files::write_file(&root, &req, &selfw).unwrap();
        assert!(wait_for(&v, |b| b
            .iter()
            .flat_map(|x| &x.changes)
            .any(|c| c.rel == "a.tex")));
        let all: Vec<FsChange> = v.lock().iter().flat_map(|b| b.changes.clone()).collect();
        let c = all.iter().rfind(|c| c.rel == "a.tex").unwrap();
        assert_eq!(
            c.kind,
            FsChangeKind::Modified,
            "renommage atomique rapporté comme modified : {all:?}"
        );
        assert!(!c.external, "{all:?}");
        assert!(!all.iter().any(|c| c.rel.contains("cartouche-tmp")));
        v.lock().clear();
        // Écriture externe (agent).
        std::thread::sleep(Duration::from_millis(50));
        std::fs::write(root.join("a.tex"), "agent").unwrap();
        assert!(wait_for(&v, |b| b
            .iter()
            .flat_map(|x| &x.changes)
            .any(|c| c.rel == "a.tex" && c.external)));
        let all: Vec<FsChange> = v.lock().iter().flat_map(|b| b.changes.clone()).collect();
        let c = all.iter().rfind(|c| c.rel == "a.tex").unwrap();
        assert_eq!(
            c.hash.as_deref(),
            Some(crate::files::textfile::hash_bytes(b"agent").as_str())
        );
        v.lock().clear();
        // PDF de sortie : pas dans fs://changed mais signalé.
        std::fs::write(root.join(".build/main.pdf"), "%PDF").unwrap();
        assert!(wait_for(&v, |b| b.iter().any(|x| x.out_pdf_changed)));
        assert!(
            v.lock()
                .iter()
                .all(|b| b.changes.iter().all(|c| !c.rel.starts_with(".build")))
        );
    }

    #[test]
    fn burst_is_batched() {
        let d = tempfile::tempdir().unwrap();
        let root = dunce::canonicalize(d.path()).unwrap();
        let (v, cb) = collect();
        let _w = watch(
            root.clone(),
            Arc::new(parking_lot::RwLock::new(vec![])),
            Arc::new(SelfWrites::new()),
            cb,
        )
        .unwrap();
        std::thread::sleep(Duration::from_millis(150));
        let t = std::time::Instant::now();
        for i in 0..500 {
            std::fs::write(root.join(format!("f{}.tex", i % 50)), format!("{i}")).unwrap();
            std::thread::sleep(Duration::from_micros(1500));
        }
        let elapsed = t.elapsed();
        std::thread::sleep(Duration::from_millis(400));
        let n = v.lock().len();
        let budget = (elapsed.as_millis() as usize / 100) + 3;
        assert!(
            n <= budget.max(12),
            "{n} lots pour une rafale de {elapsed:?}"
        );
        let files: std::collections::HashSet<String> = v
            .lock()
            .iter()
            .flat_map(|b| b.changes.iter().map(|c| c.rel.clone()))
            .collect();
        assert_eq!(files.len(), 50);
    }
}
