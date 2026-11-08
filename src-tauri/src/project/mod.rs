// SPDX-License-Identifier: GPL-3.0-or-later
//! Projet ouvert (PRJ-*) : ouverture, racine, plan, confiance, index de
//! fichiers, surveillance, tampons non enregistrés, fournisseur de jobs.

pub mod recent;
pub mod sources;
pub mod trust;
pub mod workspace;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Weak};
use std::time::Duration;

use globset::GlobSet;
use parking_lot::{Mutex, RwLock};

use crate::compile::runner::JobSpec;
use crate::compile::service::{AfterBuild, SpecProvider};
use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events;
use crate::ipc::types::*;
use crate::state::Core;
use sources::ProjectSources;

/// Nombre maximal d'entrées de l'arbre (FileTreeSnapshot).
pub const MAX_ENTRIES: usize = 20_000;
pub const OUTLINE_DEBOUNCE: Duration = Duration::from_millis(300);

pub struct Project {
    /// Dossier canonique (sans `\\?\`).
    pub dir: PathBuf,
    pub name: String,
    pub single_file: bool,
    /// Index des fichiers (relatifs).
    pub files: RwLock<Vec<String>>,
    /// Entrées de l'arbre, avec dossiers.
    pub entries: RwLock<Vec<FsEntry>>,
    pub truncated: RwLock<bool>,
    pub explicit_root: RwLock<Option<String>>,
    pub active: RwLock<Option<String>>,
    pub root: RwLock<RootInfo>,
    pub overlay: crate::search::Overlay,
    pub selection: RwLock<Option<SelectionReport>>,
    pub trust: RwLock<TrustState>,
    pub trust_reasons: RwLock<Vec<TrustReason>>,
    pub outline: RwLock<Option<Outline>>,
    pub outline_gen: Mutex<u64>,
    pub watcher: Mutex<Option<crate::fs_watch::Watcher>>,
    pub out_dirs: Arc<RwLock<Vec<String>>>,
    pub search_cancel: Mutex<Option<(String, tokio_util::sync::CancellationToken)>>,
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| crate::files::paths::display_abs(p))
}

impl Project {
    pub fn sources<'a>(
        &self,
        files: &'a [String],
        overlay: &'a HashMap<String, String>,
    ) -> ProjectSources<'a> {
        ProjectSources {
            root_dir: self.dir.clone(),
            files,
            overlay,
        }
    }

    pub fn root_rel(&self) -> Option<String> {
        self.root.read().root_rel.clone()
    }

    /// Dossier de sortie relatif au projet pour la racine courante.
    pub fn out_dir_rel(&self, out_dir: &str) -> String {
        let root_parent = self
            .root_rel()
            .map(|r| texmeta::parent_dir(&r).to_string())
            .unwrap_or_default();
        let o = out_dir.trim_matches(['/', '\\']).replace('\\', "/");
        if root_parent.is_empty() {
            o
        } else {
            format!("{root_parent}/{o}")
        }
    }
}

/// Liste les fichiers du projet (masquage `files.exclude`, PRJ-01).
pub fn scan_tree(dir: &Path, exclude: &Option<GlobSet>) -> (Vec<FsEntry>, Vec<String>, bool) {
    let mut entries = Vec::new();
    let mut files = Vec::new();
    let mut truncated = false;
    let walker = ignore::WalkBuilder::new(dir)
        .hidden(false)
        .git_ignore(false)
        .ignore(false)
        .parents(false)
        .filter_entry(|e| {
            let n = e.file_name().to_string_lossy();
            !(n == ".git" || n == "node_modules")
        })
        .build();
    for e in walker.flatten() {
        let Some(rel) = crate::files::paths::to_rel(dir, e.path()) else {
            continue;
        };
        if rel.ends_with(".cartouche-tmp") {
            continue;
        }
        if entries.len() >= MAX_ENTRIES {
            truncated = true;
            break;
        }
        let Ok(meta) = e.metadata() else { continue };
        let is_dir = meta.is_dir();
        let excluded = exclude
            .as_ref()
            .is_some_and(|g| g.is_match(&rel) || (is_dir && g.is_match(format!("{rel}/x"))));
        if !is_dir {
            files.push(rel.clone());
        }
        entries.push(FsEntry {
            role: crate::files::role_of(&rel, is_dir),
            rel,
            kind: if is_dir {
                EntryKind::Dir
            } else {
                EntryKind::File
            },
            size_bytes: if is_dir { 0 } else { meta.len() },
            mtime_ms: crate::files::mtime_ms(&meta),
            excluded,
        });
    }
    (entries, files, truncated)
}

impl Core {
    fn files_exclude(&self) -> Vec<String> {
        self.setting("files.exclude")
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default()
    }

    fn recipe_setting(&self) -> RecipeId {
        self.setting_str("compile.recipe")
            .and_then(|s| RecipeId::parse(&s))
            .unwrap_or(RecipeId::LatexmkPdf)
    }

    /// Calcule `RootInfo` pour l'état courant du projet.
    pub fn compute_root(&self, p: &Project) -> RootInfo {
        let files = p.files.read().clone();
        let overlay = p.overlay.read().clone();
        let src = p.sources(&files, &overlay);
        let explicit = p.explicit_root.read().clone();
        let active = p.active.read().clone();
        let det = texmeta::detect_root(
            &texmeta::RootQuery {
                explicit: explicit.as_deref(),
                active: active.as_deref(),
                folder_name: &p.name,
            },
            &src,
        );
        let magic = det
            .root
            .as_deref()
            .and_then(|r| texmeta::SourceSet::text(&src, r))
            .map(|t| texmeta::parse_magic(&t))
            .unwrap_or_default();
        let includes = det
            .root
            .as_deref()
            .map(|r| {
                texmeta::build_graph(r, &src)
                    .files
                    .into_iter()
                    .skip(1)
                    .collect()
            })
            .unwrap_or_default();
        let (recipe, from_magic) =
            crate::compile::recipes::choose(self.recipe_setting(), magic.program, &self.tex());
        RootInfo {
            root_rel: det.root,
            reason: det.reason,
            candidates: det.candidates,
            magic,
            recipe,
            recipe_from_magic: from_magic,
            includes,
        }
    }

    /// Recalcule la racine ; émet `project://root-changed` si elle change.
    pub fn refresh_root(&self, p: &Project, force_emit: bool) -> RootInfo {
        let r = self.compute_root(p);
        let changed = *p.root.read() != r;
        *p.root.write() = r.clone();
        // Dossier de sortie à ignorer par le watcher.
        let out = self
            .setting_str("compile.outDir")
            .unwrap_or_else(|| ".build".into());
        let mut outs = vec![out.trim_matches('/').to_string(), p.out_dir_rel(&out)];
        outs.dedup();
        *p.out_dirs.write() = outs;
        if changed || force_emit {
            self.emitter.emit(events::PROJECT_ROOT_CHANGED, &r);
            if r.reason == RootReason::Ambiguous && changed {
                self.notify.ambiguous_root(&r.candidates);
            }
        }
        r
    }

    pub fn compute_outline(&self, p: &Project) -> Outline {
        let files = p.files.read().clone();
        let overlay = p.overlay.read().clone();
        let src = p.sources(&files, &overlay);
        let root = p.root_rel();
        let nodes = root
            .as_deref()
            .map(|r| texmeta::build_outline(r, &src))
            .unwrap_or_default();
        Outline {
            root_rel: root,
            nodes,
            generated_at_ms: now_ms(),
        }
    }

    /// Plan recalculé après 300 ms sans nouvelle demande, puis émis.
    pub fn schedule_outline(self: &Arc<Self>, p: &Arc<Project>) {
        let generation = {
            let mut g = p.outline_gen.lock();
            *g += 1;
            *g
        };
        let core = Arc::downgrade(self);
        let proj = Arc::downgrade(p);
        self.rt.spawn(async move {
            tokio::time::sleep(OUTLINE_DEBOUNCE).await;
            let (Some(core), Some(p)) = (core.upgrade(), proj.upgrade()) else {
                return;
            };
            if *p.outline_gen.lock() != generation {
                return;
            }
            let c2 = core.clone();
            let p2 = p.clone();
            let o = tokio::task::spawn_blocking(move || c2.compute_outline(&p2)).await;
            if let Ok(o) = o {
                let changed = p.outline.read().as_ref().map(|x| &x.nodes) != Some(&o.nodes);
                *p.outline.write() = Some(o.clone());
                if changed {
                    core.emitter.emit(events::PROJECT_OUTLINE, &o);
                }
            }
        });
    }

    fn project_info(&self, p: &Project) -> ProjectInfo {
        let out = self
            .setting_str("compile.outDir")
            .unwrap_or_else(|| ".build".into());
        let root = p.root.read().clone();
        let pdf_up_to_date = root
            .root_rel
            .as_deref()
            .map(|r| self.pdf_freshness(p, r, &out).is_some_and(|stale| !stale))
            .unwrap_or(false);
        ProjectInfo {
            root_dir: crate::files::paths::display_abs(&p.dir),
            name: p.name.clone(),
            single_file: p.single_file,
            trust: *p.trust.read(),
            trust_reasons: p.trust_reasons.read().clone(),
            has_tex_files: p
                .files
                .read()
                .iter()
                .any(|f| f.to_ascii_lowercase().ends_with(".tex")),
            out_dir: p.out_dir_rel(&out),
            pdf_up_to_date,
            root,
        }
    }

    /// `Some(stale)` si `<outDir>/<racine>.pdf` existe ; stale = plus ancien qu'une source.
    pub fn pdf_freshness(&self, p: &Project, root_rel: &str, out_dir: &str) -> Option<bool> {
        let root_abs = p.dir.join(root_rel);
        let root_dir = root_abs.parent()?.to_path_buf();
        let stem = root_abs.file_stem()?.to_string_lossy().into_owned();
        let pdf = root_dir.join(out_dir).join(format!("{stem}.pdf"));
        let pdf_t = std::fs::metadata(&pdf).ok()?.modified().ok()?;
        let mut srcs = vec![root_rel.to_string()];
        srcs.extend(p.root.read().includes.iter().cloned());
        let stale = srcs.iter().any(|s| {
            std::fs::metadata(p.dir.join(s))
                .ok()
                .and_then(|m| m.modified().ok())
                .is_some_and(|t| t > pdf_t)
        });
        Some(stale)
    }

    /// `project_open` (PRJ-01) : dossier ou fichier `.tex` (mode fichier seul).
    pub fn open_project(self: &Arc<Self>, path: &str) -> Result<ProjectInfo, IpcError> {
        let p = PathBuf::from(path);
        let meta = std::fs::metadata(&p).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => IpcError::not_found(format!("« {path} »")),
            _ => IpcError::io(&e, "Ouverture du projet impossible"),
        })?;
        let (dir, single_file, explicit) = if meta.is_dir() {
            (p.clone(), false, None)
        } else {
            let parent = p
                .parent()
                .ok_or_else(|| IpcError::invalid("Fichier sans dossier parent."))?
                .to_path_buf();
            (parent, true, Some(file_name(&p)))
        };
        let dir = crate::files::paths::canonical(&dir)
            .map_err(|e| IpcError::io(&e, "Ouverture du projet impossible"))?;
        self.close_project();
        let name = file_name(&dir);
        let abs = crate::files::paths::display_abs(&dir);
        // Réglages du projet.
        let cart = dir.join(".cartouche");
        if let Some(bad) = self
            .settings
            .lock()
            .open_project(cart.join("settings.json"))
        {
            self.notify.warning(
                NotificationSource::Project,
                "Les réglages du projet étaient illisibles : valeurs par défaut utilisées.",
                Some(crate::files::paths::display_abs(&bad)),
            );
        }
        let exclude = crate::search::globset(&self.files_exclude()).ok().flatten();
        let (entries, files, truncated) = scan_tree(&dir, &exclude);
        let explicit = explicit
            .or_else(|| {
                if single_file {
                    None
                } else {
                    self.recents.lock().explicit_root(&abs)
                }
            })
            .filter(|r| files.iter().any(|f| f == r));
        let project = Arc::new(Project {
            dir: dir.clone(),
            name: name.clone(),
            single_file,
            files: RwLock::new(files),
            entries: RwLock::new(entries),
            truncated: RwLock::new(truncated),
            explicit_root: RwLock::new(explicit),
            active: RwLock::new(None),
            root: RwLock::new(RootInfo {
                root_rel: None,
                reason: RootReason::None,
                candidates: vec![],
                magic: Default::default(),
                recipe: RecipeId::LatexmkPdf,
                recipe_from_magic: false,
                includes: vec![],
            }),
            overlay: Default::default(),
            selection: RwLock::new(None),
            trust: RwLock::new(TrustState::Trusted),
            trust_reasons: RwLock::new(vec![]),
            outline: RwLock::new(None),
            outline_gen: Mutex::new(0),
            watcher: Mutex::new(None),
            out_dirs: Arc::new(RwLock::new(vec![".build".into()])),
            search_cancel: Mutex::new(None),
        });
        let root = self.refresh_root(&project, false);
        // Confiance (PRJ-06).
        let settings_exec = self.settings.lock().project_requests_execution();
        let reasons = trust::reasons(
            &project.files.read(),
            root.magic.wants_shell_escape,
            settings_exec,
        );
        let stored = self.trust.lock().get(&trust::key(&dir)).copied();
        let state = trust::effective(stored, &reasons);
        *project.trust.write() = state;
        *project.trust_reasons.write() = reasons;
        // Les réglages sensibles du projet ne s'appliquent qu'à un dossier approuvé.
        let snap = {
            let mut st = self.settings.lock();
            st.project_trusted = state == TrustState::Trusted;
            st.snapshot()
        };
        self.emitter.emit(events::SETTINGS_CHANGED, &snap);
        *self.project.write() = Some(project.clone());
        self.chats.set_project(Some(cart.join("chats")));
        // Récents.
        {
            let mut r = self.recents.lock();
            r.touch(&abs, &name, single_file, now_ms());
            r.save(&self.dirs.recent());
        }
        // Compilation : fournisseur de jobs.
        self.compile
            .set_provider(Some(Arc::new(ProjectSpecProvider {
                core: Arc::downgrade(self),
            })));
        // Surveillance.
        self.start_watch(&project);
        self.schedule_outline(&project);
        Ok(self.project_info(&project))
    }

    pub fn close_project(&self) {
        let old = self.project.write().take();
        self.compile.set_provider(None);
        self.compile.reset();
        self.synctex.clear();
        self.settings.lock().close_project();
        self.chats.set_project(None);
        if let Some(p) = old {
            if let Some((_, c)) = p.search_cancel.lock().take() {
                c.cancel();
            }
            p.watcher.lock().take();
        }
    }

    fn start_watch(self: &Arc<Self>, p: &Arc<Project>) {
        let core = Arc::downgrade(self);
        let proj = Arc::downgrade(p);
        let res = crate::fs_watch::watch(
            p.dir.clone(),
            p.out_dirs.clone(),
            self.selfw.clone(),
            move |batch| {
                let (Some(core), Some(p)) = (core.upgrade(), proj.upgrade()) else {
                    return;
                };
                core.on_fs_batch(&p, batch);
            },
        );
        match res {
            Ok(w) => *p.watcher.lock() = Some(w),
            Err(e) => self.notify.warning(NotificationSource::Project, "La surveillance du dossier est indisponible : les modifications externes ne seront pas détectées.", Some(e.to_string())),
        }
    }

    /// Traitement d'un lot du watcher.
    pub fn on_fs_batch(self: &Arc<Self>, p: &Arc<Project>, batch: crate::fs_watch::Batch) {
        if batch.settings_changed && self.settings.lock().reload() {
            // Réglages de projet modifiés sur le disque (agent, git pull) : nouvelle raison de
            // demander la confiance si le dossier n'a pas été approuvé explicitement.
            if self.settings.lock().project_requests_execution()
                && !p
                    .trust_reasons
                    .read()
                    .contains(&TrustReason::ProjectSettings)
            {
                p.trust_reasons.write().push(TrustReason::ProjectSettings);
                self.downgrade_unless_chosen(p);
                let info = self.project_info(p);
                self.emitter.emit(events::PROJECT_TRUST_CHANGED, &info);
            }
            let snap = self.settings.lock().snapshot();
            self.emitter.emit(events::SETTINGS_CHANGED, &snap);
        }
        if batch.changes.is_empty() {
            return;
        }
        // Index de fichiers et arbre.
        let exclude = crate::search::globset(&self.files_exclude()).ok().flatten();
        let mut tree_changed = false;
        {
            let mut files = p.files.write();
            let mut entries = p.entries.write();
            for c in &batch.changes {
                let remove = |rel: &str, files: &mut Vec<String>, entries: &mut Vec<FsEntry>| {
                    let pre = format!("{rel}/");
                    files.retain(|f| f != rel && !f.starts_with(&pre));
                    entries.retain(|e| e.rel != rel && !e.rel.starts_with(&pre));
                };
                match c.kind {
                    FsChangeKind::Removed => {
                        remove(&c.rel, &mut files, &mut entries);
                        tree_changed = true;
                    }
                    FsChangeKind::Renamed | FsChangeKind::Created | FsChangeKind::Modified => {
                        if let Some(f) = &c.from_rel {
                            remove(f, &mut files, &mut entries);
                        }
                        if c.entry_kind == EntryKind::File && !files.contains(&c.rel) {
                            files.push(c.rel.clone());
                            tree_changed = true;
                        }
                        let entry =
                            crate::files::entry_for(&p.dir, &c.rel, false)
                                .ok()
                                .map(|mut e| {
                                    e.excluded =
                                        exclude.as_ref().is_some_and(|g| g.is_match(&e.rel));
                                    e
                                });
                        if let Some(e) = entry {
                            match entries.iter_mut().find(|x| x.rel == e.rel) {
                                Some(x) => *x = e,
                                None => {
                                    if entries.len() < MAX_ENTRIES {
                                        entries.push(e);
                                    }
                                }
                            }
                        }
                    }
                }
            }
            files.sort();
        }
        self.emitter.emit(
            events::FS_CHANGED,
            &FsChangedEvent {
                changes: batch.changes.clone(),
            },
        );
        // Confiance : nouveau latexmkrc.
        let has_rc = batch.changes.iter().any(|c| {
            c.kind != FsChangeKind::Removed
                && c.rel
                    .rsplit('/')
                    .next()
                    .is_some_and(|n| n == "latexmkrc" || n == ".latexmkrc")
        });
        if has_rc && !p.trust_reasons.read().contains(&TrustReason::Latexmkrc) {
            p.trust_reasons.write().push(TrustReason::Latexmkrc);
            self.downgrade_unless_chosen(p);
            let info = self.project_info(p);
            self.emitter.emit(events::PROJECT_TRUST_CHANGED, &info);
        }
        // Racine et plan.
        let tex_touched = batch.changes.iter().any(|c| {
            c.rel.to_ascii_lowercase().ends_with(".tex")
                || c.rel.to_ascii_lowercase().ends_with(".sty")
        });
        if tex_touched || tree_changed {
            self.refresh_root(p, false);
            self.schedule_outline(p);
        }
        // Compilation sur écriture externe (CMP-10).
        let ext: Vec<&FsChange> = batch.changes.iter().filter(|c| c.external).collect();
        if !ext.is_empty() {
            self.compile.on_external_activity();
            let outs = p.out_dirs.read().clone();
            if ext.iter().any(|c| {
                c.kind != FsChangeKind::Removed
                    && crate::fs_watch::is_compilable(&c.rel)
                    && !crate::fs_watch::ignored(&c.rel, &outs)
            }) {
                self.compile.on_external_change();
            }
        }
    }

    /// `project_set_root` (règle 1) ; `None` = détection automatique.
    pub fn set_root(&self, rel: Option<String>) -> Result<RootInfo, IpcError> {
        let p = self.require_project()?;
        if let Some(r) = &rel {
            if !r.to_ascii_lowercase().ends_with(".tex") {
                return Err(IpcError::invalid(format!(
                    "« {r} » n'est pas un fichier .tex."
                )));
            }
            crate::files::paths::parse_rel(r)?;
            if !p.files.read().iter().any(|f| f == r) {
                return Err(IpcError::not_found(format!("« {r} »")));
            }
        }
        *p.explicit_root.write() = rel.clone();
        if !p.single_file {
            let mut rc = self.recents.lock();
            rc.set_explicit_root(&crate::files::paths::display_abs(&p.dir), rel);
            rc.save(&self.dirs.recent());
        }
        let r = self.refresh_root(&p, true);
        Ok(r)
    }

    /// `project_set_active_file` (PRJ-09).
    pub fn set_active(self: &Arc<Self>, rel: Option<String>) -> Result<RootInfo, IpcError> {
        let p = self.require_project()?;
        *p.active.write() = rel.clone();
        let explicit = p.explicit_root.read().is_some();
        let follows = self.setting_bool("project.rootFollowsActive");
        let current = p.root_rel();
        let redetect = {
            let files = p.files.read().clone();
            let overlay = p.overlay.read().clone();
            let src = p.sources(&files, &overlay);
            texmeta::should_redetect_on_active_change(
                explicit,
                follows,
                current.as_deref(),
                rel.as_deref(),
                &src,
            )
        };
        if redetect {
            let r = self.refresh_root(&p, false);
            if r.root_rel != current {
                self.schedule_outline(&p);
            }
            return Ok(r);
        }
        Ok(p.root.read().clone())
    }

    /// Repasse en `unknown` un dossier approuvé par défaut (sans choix mémorisé) quand une raison
    /// de demander la confiance apparaît en cours de session.
    fn downgrade_unless_chosen(&self, p: &Project) {
        if *p.trust.read() == TrustState::Trusted
            && !self.trust.lock().contains_key(&trust::key(&p.dir))
        {
            *p.trust.write() = TrustState::Unknown;
            self.settings.lock().project_trusted = false;
        }
    }

    pub fn set_trust(&self, trusted: bool) -> Result<ProjectInfo, IpcError> {
        let p = self.require_project()?;
        let state = if trusted {
            TrustState::Trusted
        } else {
            TrustState::Restricted
        };
        *p.trust.write() = state;
        let mut t = self.trust.lock();
        t.insert(trust::key(&p.dir), state);
        trust::save(&self.dirs.trust(), &t)
            .map_err(|e| IpcError::io(&e, "Enregistrement de la confiance impossible"))?;
        drop(t);
        let snap = {
            let mut st = self.settings.lock();
            st.project_trusted = trusted;
            st.snapshot()
        };
        self.emitter.emit(events::SETTINGS_CHANGED, &snap);
        let info = self.project_info(&p);
        self.emitter.emit(events::PROJECT_TRUST_CHANGED, &info);
        Ok(info)
    }

    pub fn file_tree(&self) -> Result<FileTreeSnapshot, IpcError> {
        let p = self.require_project()?;
        let mut entries = p.entries.read().clone();
        entries.sort_by(|a, b| a.rel.cmp(&b.rel));
        Ok(FileTreeSnapshot {
            entries,
            truncated: *p.truncated.read(),
        })
    }

    pub fn outline(&self) -> Result<Outline, IpcError> {
        let p = self.require_project()?;
        if let Some(o) = p.outline.read().clone() {
            return Ok(o);
        }
        let o = self.compute_outline(&p);
        *p.outline.write() = Some(o.clone());
        Ok(o)
    }

    /// `editor_state_report` : tampons sales et sélection.
    pub fn editor_report(self: &Arc<Self>, r: EditorStateReport) -> Result<(), IpcError> {
        let p = self.require_project()?;
        let mut changed = false;
        {
            let mut ov = p.overlay.write();
            let open: std::collections::HashSet<&str> =
                r.buffers.iter().map(|b| b.rel.as_str()).collect();
            let before = ov.len();
            ov.retain(|k, _| open.contains(k.as_str()));
            changed |= ov.len() != before;
            for b in &r.buffers {
                if !b.dirty {
                    changed |= ov.remove(&b.rel).is_some();
                } else if let Some(t) = &b.text {
                    ov.insert(b.rel.clone(), t.clone());
                    changed = true;
                }
            }
        }
        *p.selection.write() = r.selection;
        if let Some(a) = r.active_rel {
            *p.active.write() = Some(a);
        }
        if changed {
            self.schedule_outline(&p);
            // Commentaire magique ou inclusions modifiés dans un tampon.
            self.refresh_root(&p, false);
        }
        Ok(())
    }

    pub fn current_info(&self) -> Result<ProjectInfo, IpcError> {
        let p = self.require_project()?;
        Ok(self.project_info(&p))
    }

    /// `JobSpec` pour une demande de compilation.
    pub fn job_spec(
        &self,
        kind: CompileKind,
        trigger: CompileTrigger,
        recipe: Option<RecipeId>,
        root_rel: Option<&str>,
        job_id: &str,
    ) -> Result<JobSpec, IpcError> {
        let p = self.require_project()?;
        // Compilation à l'ouverture : décidée par le cœur, pas seulement par le webview (B-2).
        if trigger == CompileTrigger::Open && !self.setting_bool("compile.compileOnOpen") {
            return Err(IpcError::new(
                ErrorCode::Restricted,
                "La compilation à l'ouverture est désactivée pour ce dossier.",
            ));
        }
        let root = match root_rel {
            Some(r) => r.to_string(),
            None => p.root_rel().ok_or_else(|| {
                IpcError::invalid(if p.root.read().reason == RootReason::Ambiguous {
                    "Plusieurs documents racine possibles : choisissez la racine."
                } else {
                    "Aucun document racine : ouvrez un fichier .tex contenant \\documentclass."
                })
            })?,
        };
        let root_abs = crate::files::paths::resolve_in(&p.dir, &root)?;
        let info = p.root.read().clone();
        let tex = self.tex();
        let recipe = match recipe {
            Some(r) => r,
            None if info.root_rel.as_deref() == Some(root.as_str()) => info.recipe,
            None => crate::compile::recipes::choose(self.recipe_setting(), None, &tex).0,
        };
        if kind == CompileKind::Build
            && let Some(reason) = crate::compile::recipes::unavailable_reason(recipe, &tex)
        {
            return Err(IpcError::new(
                ErrorCode::Unavailable,
                if tex.kind == TexDistributionKind::None {
                    "Aucune distribution TeX trouvée. Installez MiKTeX ou TeX Live, ou utilisez Tectonic (XeTeX uniquement, environ 20 Mo).".to_string()
                } else {
                    reason
                },
            ));
        }
        if kind == CompileKind::Bibliography
            && !tex.tools.contains_key(&TexTool::Biber)
            && !tex.tools.contains_key(&TexTool::Bibtex)
        {
            return Err(IpcError::unavailable(
                "Ni biber ni bibtex n'ont été trouvés.",
            ));
        }
        let files = p.files.read().clone();
        let overlay = p.overlay.read().clone();
        let src = p.sources(&files, &overlay);
        let graph = texmeta::build_graph(&root, &src);
        let trusted = *p.trust.read() == TrustState::Trusted;
        let extra: Vec<String> = self
            .setting("compile.extraArgs")
            .as_array()
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        // Mode restreint : seules les options sans effet d'exécution passent (PRJ-06).
        let (extra, dropped) = crate::compile::recipes::sanitize_extra_args(&extra, trusted);
        if !dropped.is_empty() {
            self.notify.warning(
                NotificationSource::Compile,
                "Mode restreint : options de compilation ignorées.",
                Some(dropped.join(" ")),
            );
        }
        let root_dir = root_abs.parent().unwrap_or(&p.dir).to_path_buf();
        let out_dir = self
            .setting_str("compile.outDir")
            .unwrap_or_else(|| ".build".into());
        Ok(JobSpec {
            job_id: job_id.to_string(),
            kind,
            trigger,
            recipe,
            root_rel: root.clone(),
            project_dir: p.dir.clone(),
            root_file: file_name(&root_abs),
            out_dir,
            tex,
            trusted,
            shell_escape: self.setting_bool("compile.shellEscape")
                || (trusted && info.magic.wants_shell_escape),
            extra_args: extra,
            stall_timeout: Duration::from_millis(
                self.setting_u64("compile.stallTimeoutMs").max(10_000),
            ),
            miktex_enable_installer: self.setting_bool("tex.miktexEnableInstaller"),
            bib_program: info.magic.bib_program,
            has_bibliography: graph
                .edges
                .values()
                .flatten()
                .any(|e| e.kind == texmeta::IncludeKind::Bibliography),
            bib_files: graph.bib_files.iter().map(|b| p.dir.join(b)).collect(),
            include_dirs: {
                let root_parent = texmeta::parent_dir(&root).to_string();
                let mut dirs: Vec<String> = graph
                    .files
                    .iter()
                    .filter_map(|f| {
                        let d = texmeta::parent_dir(f);
                        let rel = if root_parent.is_empty() {
                            Some(d)
                        } else {
                            d.strip_prefix(&root_parent)
                                .map(|x| x.trim_start_matches('/'))
                        };
                        rel.filter(|x| !x.is_empty()).map(str::to_string)
                    })
                    .collect();
                dirs.sort();
                dirs.dedup();
                dirs
            },
            copy_pdf_to_root_dir: self.setting_bool("compile.copyPdfToRootDir"),
            root_dir,
        })
    }

    /// `pdf_open_existing`.
    pub fn open_existing_pdf(
        &self,
        root_rel: Option<String>,
    ) -> Result<Option<PdfDocumentRef>, IpcError> {
        let p = self.require_project()?;
        let Some(root) = root_rel.or_else(|| p.root_rel()) else {
            return Ok(None);
        };
        let out = self
            .setting_str("compile.outDir")
            .unwrap_or_else(|| ".build".into());
        let Some(stale) = self.pdf_freshness(&p, &root, &out) else {
            return Ok(None);
        };
        let root_abs = p.dir.join(&root);
        let root_dir = root_abs.parent().unwrap_or(&p.dir).to_path_buf();
        let stem = root_abs
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        let pdf = root_dir.join(&out).join(format!("{stem}.pdf"));
        let r = self
            .pdf
            .load(&pdf, stale)
            .map_err(|e| IpcError::io(&e, "Lecture du PDF impossible"))?;
        let backend = self
            .setting_str("synctex.backend")
            .unwrap_or_else(|| "auto".into());
        self.synctex.load(&r.build_id, &pdf, &root_dir, &backend);
        self.compile.set_last_success_pdf(r.clone());
        Ok(Some(r))
    }
}

/// Fournisseur de jobs du projet ouvert.
pub struct ProjectSpecProvider {
    pub core: Weak<Core>,
}

impl SpecProvider for ProjectSpecProvider {
    fn spec(
        &self,
        kind: CompileKind,
        trigger: CompileTrigger,
        recipe: Option<RecipeId>,
        root_rel: Option<&str>,
        job_id: &str,
    ) -> Result<JobSpec, IpcError> {
        self.core
            .upgrade()
            .ok_or_else(IpcError::no_project)?
            .job_spec(kind, trigger, recipe, root_rel, job_id)
    }
    fn auto_enabled(&self) -> bool {
        self.core.upgrade().is_some_and(|c| {
            matches!(
                c.setting_str("compile.autoMode").as_deref(),
                Some("onSave") | Some("idle")
            )
        })
    }
    fn quiet_ms(&self) -> u64 {
        self.core
            .upgrade()
            .map(|c| c.setting_u64("compile.externalQuietMs"))
            .filter(|&v| v > 0)
            .unwrap_or(1000)
    }
}

/// Après une compilation : index SyncTeX et métriques.
pub struct AfterBuildHook(pub Weak<Core>);

impl AfterBuild for AfterBuildHook {
    fn after_build(&self, spec: &JobSpec, result: &CompileResult) {
        let Some(core) = self.0.upgrade() else { return };
        if let Some(pdf) = &result.pdf {
            let backend = core
                .setting_str("synctex.backend")
                .unwrap_or_else(|| "auto".into());
            core.synctex.load(
                &pdf.build_id,
                &spec.out_file("pdf"),
                &spec.root_dir,
                &backend,
            );
        }
    }
}
