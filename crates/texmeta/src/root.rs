// SPDX-License-Identifier: GPL-3.0-or-later
//! Détection du document racine selon les 6 règles de la spec UX 6.2 (PRJ-02),
//! et politique de changement d'onglet (PRJ-09).

use serde::{Deserialize, Serialize};

use crate::SourceSet;
use crate::includes::{CodeText, build_graph, command_at, join_rel, memchr_iter, parent_dir};
use crate::magic::parse_magic;
use crate::scan::{read_group, read_optional};

/// TS : `RootReason`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RootReason {
    Explicit,
    MagicComment,
    IncludesActive,
    Subfiles,
    ActiveHasDocumentclass,
    NameHeuristic,
    SingleCandidate,
    Ambiguous,
    None,
}

/// `\documentclass` trouvé dans un fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocClass {
    pub class: String,
    pub options: Option<String>,
    pub line: u32,
}

/// Cherche `\documentclass[opts]{class}` hors commentaires.
pub fn find_documentclass(text: &str) -> Option<DocClass> {
    // Raccourci : la plupart des fichiers inclus n'en contiennent pas.
    if !text.contains("\\documentclass") {
        return None;
    }
    let ct = CodeText::new(text);
    let code = ct.code.as_str();
    for pos in memchr_iter(code) {
        let (name, end) = command_at(code, pos + 1);
        if name != "documentclass" {
            continue;
        }
        let mut p = end;
        let mut options = None;
        if let Some((o, p2)) = read_optional(code, p) {
            options = Some(o.trim().to_string());
            p = p2;
        }
        let (class, _) = read_group(code, p)?;
        return Some(DocClass {
            class: class.trim().to_string(),
            options,
            line: ct.line_of(pos),
        });
    }
    None
}

/// Entrée de la détection.
#[derive(Debug, Clone, Default)]
pub struct RootQuery<'a> {
    /// Racine choisie explicitement (règle 1).
    pub explicit: Option<&'a str>,
    /// Fichier actif.
    pub active: Option<&'a str>,
    /// Nom du dossier du projet (règle 6).
    pub folder_name: &'a str,
}

/// Résultat de la détection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootDetection {
    pub root: Option<String>,
    pub reason: RootReason,
    /// Candidats (fichiers avec `\documentclass`, hors classe `subfiles`) ;
    /// en cas d'ambiguïté, les candidats en concurrence.
    pub candidates: Vec<String>,
}

fn is_standalone_root(dc: &DocClass) -> bool {
    dc.class != "subfiles" && dc.class != "standalone"
}

fn basename(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn name_heuristic(cands: &[String], folder_name: &str) -> Option<String> {
    let folder = format!("{}.tex", folder_name.to_lowercase());
    let names = [
        "main.tex",
        "rapport.tex",
        "memoire.tex",
        "mémoire.tex",
        folder.as_str(),
    ];
    for n in names {
        let m: Vec<&String> = cands
            .iter()
            .filter(|c| basename(c).to_lowercase() == n)
            .collect();
        match m.len() {
            1 => return Some(m[0].clone()),
            0 => continue,
            _ => {
                // Plusieurs fichiers de même nom : le moins profond l'emporte s'il est unique.
                let min = m.iter().map(|c| c.matches('/').count()).min().unwrap_or(0);
                let shallow: Vec<&&String> =
                    m.iter().filter(|c| c.matches('/').count() == min).collect();
                if shallow.len() == 1 {
                    return Some((*shallow[0]).clone());
                }
                return None;
            }
        }
    }
    None
}

/// Liste des racines candidates (fichiers `.tex` avec `\documentclass` autonome).
pub fn candidates(sources: &dyn SourceSet) -> Vec<String> {
    let mut v: Vec<String> = sources
        .tex_files()
        .into_iter()
        .filter(|f| {
            sources
                .text(f)
                .and_then(|t| find_documentclass(&t))
                .is_some_and(|dc| is_standalone_root(&dc))
        })
        .collect();
    v.sort();
    v
}

/// Applique les règles 1 à 6.
pub fn detect_root(q: &RootQuery<'_>, sources: &dyn SourceSet) -> RootDetection {
    let all = candidates(sources);
    // Règle 1 : racine explicite.
    if let Some(e) = q.explicit {
        return RootDetection {
            root: Some(e.to_string()),
            reason: RootReason::Explicit,
            candidates: all,
        };
    }
    if let Some(active) = q.active {
        let active_text = sources.text(active);
        // Règle 2 : commentaire magique du fichier actif.
        if let Some(t) = &active_text {
            let m = parse_magic(t);
            if let Some(r) = m.root
                && let Some(p) = join_rel(parent_dir(active), &r)
                && sources.exists(&p)
            {
                return RootDetection {
                    root: Some(p),
                    reason: RootReason::MagicComment,
                    candidates: all,
                };
            }
        }
        // Règle 3 : un fichier avec \documentclass inclut le fichier actif.
        let including: Vec<String> = all
            .iter()
            .filter(|c| !c.eq_ignore_ascii_case(active))
            .filter(|c| build_graph(c, sources).contains(active))
            .cloned()
            .collect();
        match including.len() {
            1 => {
                return RootDetection {
                    root: Some(including[0].clone()),
                    reason: RootReason::IncludesActive,
                    candidates: all,
                };
            }
            n if n > 1 => {
                if let Some(r) = name_heuristic(&including, q.folder_name) {
                    return RootDetection {
                        root: Some(r),
                        reason: RootReason::NameHeuristic,
                        candidates: including,
                    };
                }
                return RootDetection {
                    root: None,
                    reason: RootReason::Ambiguous,
                    candidates: including,
                };
            }
            _ => {}
        }
        if let Some(t) = &active_text
            && let Some(dc) = find_documentclass(t)
        {
            // Règle 4 : classe subfiles.
            if dc.class == "subfiles"
                && let Some(opt) = dc.options.as_deref()
            {
                let mut target = opt.trim().to_string();
                if !target.ends_with(".tex") {
                    target.push_str(".tex");
                }
                if let Some(p) = join_rel(parent_dir(active), &target)
                    && sources.exists(&p)
                {
                    return RootDetection {
                        root: Some(p),
                        reason: RootReason::Subfiles,
                        candidates: all,
                    };
                }
            }
            // Règle 5 : le fichier actif contient \documentclass.
            if is_standalone_root(&dc) {
                return RootDetection {
                    root: Some(active.to_string()),
                    reason: RootReason::ActiveHasDocumentclass,
                    candidates: all,
                };
            }
        }
    }
    // Règle 6 : candidats du projet.
    match all.len() {
        0 => RootDetection {
            root: None,
            reason: RootReason::None,
            candidates: all,
        },
        1 => RootDetection {
            root: Some(all[0].clone()),
            reason: RootReason::SingleCandidate,
            candidates: all,
        },
        _ => match name_heuristic(&all, q.folder_name) {
            Some(r) => RootDetection {
                root: Some(r),
                reason: RootReason::NameHeuristic,
                candidates: all,
            },
            None => RootDetection {
                root: None,
                reason: RootReason::Ambiguous,
                candidates: all,
            },
        },
    }
}

/// Politique PRJ-09 : faut-il recalculer la racine quand le fichier actif change ?
///
/// - racine explicite : jamais ;
/// - `follows_active = true` : toujours ;
/// - sinon : seulement si le nouveau fichier n'appartient pas au graphe de la racine actuelle
///   (ou s'il n'y a pas de racine actuelle).
pub fn should_redetect_on_active_change(
    explicit: bool,
    follows_active: bool,
    current_root: Option<&str>,
    new_active: Option<&str>,
    sources: &dyn SourceSet,
) -> bool {
    if explicit {
        return false;
    }
    if follows_active {
        return true;
    }
    let Some(root) = current_root else {
        return true;
    };
    let Some(active) = new_active else {
        return false;
    };
    if !active.to_ascii_lowercase().ends_with(".tex") {
        return false;
    }
    !build_graph(root, sources).contains(active)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn documentclass_scan() {
        let d =
            find_documentclass("% \\documentclass{fake}\n\\documentclass[11pt,a4paper]{report}\n")
                .unwrap();
        assert_eq!(d.class, "report");
        assert_eq!(d.options.as_deref(), Some("11pt,a4paper"));
        assert_eq!(d.line, 2);
        assert!(find_documentclass("\\section{x}").is_none());
    }
}
