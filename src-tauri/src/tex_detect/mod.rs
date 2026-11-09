// SPDX-License-Identifier: GPL-3.0-or-later
//! Détection de la distribution TeX (TEX-01 à TEX-03, TEX-08) et rapport
//! d'environnement (`EnvReport`, planche 2 de `mockup_states.html`).

pub mod env;
pub mod miktex;
pub mod tectonic_dl;
#[cfg(unix)]
pub mod unix;
#[cfg(windows)]
pub mod windows;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::ipc::types::*;
use crate::proc::resolve::{Fs, find_in_dir, find_in_path};

pub const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// Dossiers `bin` candidats, dans l'ordre (TEX-01, étape 3).
pub fn known_bin_dirs() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        windows::known_bin_dirs()
    }
    #[cfg(unix)]
    {
        unix::known_bin_dirs()
    }
}

/// Résultat de la recherche des outils, avant les sondes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Located {
    pub bin_dir: Option<PathBuf>,
    pub tools: BTreeMap<TexTool, PathBuf>,
}

const ENGINE_TOOLS: [TexTool; 10] = [
    TexTool::Latexmk,
    TexTool::Pdflatex,
    TexTool::Xelatex,
    TexTool::Lualatex,
    TexTool::Biber,
    TexTool::Bibtex,
    TexTool::Makeindex,
    TexTool::Synctex,
    TexTool::Kpsewhich,
    TexTool::Initexmf,
];

fn fill_from_dir(fs: &dyn Fs, dir: &Path, loc: &mut Located) {
    for t in ENGINE_TOOLS {
        if !loc.tools.contains_key(&t)
            && let Some(p) = find_in_dir(fs, dir, t.exe_name())
        {
            loc.tools.insert(t, p);
        }
    }
}

/// Localise les outils (TEX-01) : `tex.binDir`, PATH, emplacements connus,
/// puis Tectonic (`tex.binDir`, PATH, dossier d'outils).
pub fn locate(
    fs: &dyn Fs,
    bin_dir_setting: Option<&Path>,
    path_var: Option<&std::ffi::OsStr>,
    known: &[PathBuf],
    tools_dir: &Path,
) -> Located {
    let mut loc = Located::default();
    // (1) tex.binDir
    if let Some(b) = bin_dir_setting
        && fs.is_dir(b)
        && find_in_dir(fs, b, "pdflatex").is_some()
    {
        loc.bin_dir = Some(b.to_path_buf());
        fill_from_dir(fs, b, &mut loc);
    }
    // (2) PATH
    if loc.bin_dir.is_none() {
        let pdf = match path_var {
            Some(p) => {
                let mut found = None;
                for d in std::env::split_paths(p) {
                    if let Some(x) = find_in_dir(fs, &d, "pdflatex") {
                        found = Some(x);
                        break;
                    }
                }
                found
            }
            None => find_in_path("pdflatex", None),
        };
        if let Some(p) = pdf
            && let Some(dir) = p.parent()
        {
            loc.bin_dir = Some(dir.to_path_buf());
            fill_from_dir(fs, dir, &mut loc);
        }
    }
    // (3) emplacements connus
    if loc.bin_dir.is_none() {
        for d in known {
            if fs.is_dir(d) && find_in_dir(fs, d, "pdflatex").is_some() {
                loc.bin_dir = Some(d.clone());
                fill_from_dir(fs, d, &mut loc);
                break;
            }
        }
    }
    // (4) Tectonic
    let mut tdirs: Vec<PathBuf> = Vec::new();
    if let Some(b) = bin_dir_setting {
        tdirs.push(b.to_path_buf());
    }
    let tectonic = tdirs
        .iter()
        .find_map(|d| find_in_dir(fs, d, "tectonic"))
        .or_else(|| match path_var {
            Some(p) => std::env::split_paths(p).find_map(|d| find_in_dir(fs, &d, "tectonic")),
            None => find_in_path("tectonic", None),
        })
        .or_else(|| find_in_dir(fs, &tools_dir.join("tectonic"), "tectonic"));
    if let Some(t) = tectonic {
        loc.tools.insert(TexTool::Tectonic, t);
    }
    loc
}

/// Analyse de `pdflatex --version` (TEX-02).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionInfo {
    pub kind: TexDistributionKind,
    pub year: Option<u32>,
    pub version: Option<String>,
}

pub fn parse_engine_version(out: &str) -> Option<VersionInfo> {
    let first = out.lines().find(|l| !l.trim().is_empty())?;
    let re_mik = regex::Regex::new(r"MiKTeX[ -](\d+(?:\.\d+)*)").unwrap();
    let re_tl = regex::Regex::new(r"TeX Live (\d{4})").unwrap();
    let head: String = out.lines().take(3).collect::<Vec<_>>().join(" ");
    if let Some(c) = re_mik.captures(&head) {
        return Some(VersionInfo {
            kind: TexDistributionKind::Miktex,
            year: None,
            version: Some(c[1].to_string()),
        });
    }
    if let Some(c) = re_tl.captures(&head) {
        let year: u32 = c[1].parse().ok()?;
        return Some(VersionInfo {
            kind: TexDistributionKind::Texlive,
            year: Some(year),
            version: Some(format!("TeX Live {year}")),
        });
    }
    // Distribution non identifiée (Debian texlive, W32TeX...) : traitée comme TeX Live.
    if first.contains("pdfTeX")
        || first.contains("XeTeX")
        || first.contains("LuaHBTeX")
        || first.contains("LuaTeX")
    {
        return Some(VersionInfo {
            kind: TexDistributionKind::Texlive,
            year: None,
            version: None,
        });
    }
    None
}

/// `perl -v` : "This is perl 5, version 38, subversion 2 (v5.38.2)".
pub fn parse_perl_version(out: &str) -> Option<String> {
    let re = regex::Regex::new(r"\(v(\d+\.\d+\.\d+)\)").unwrap();
    re.captures(out)
        .map(|c| c[1].to_string())
        .or_else(|| out.contains("This is perl").then(|| "5".to_string()))
}

/// Perl d'une couche d'émulation POSIX (MSYS de Git pour Windows, Cygwin), d'après `perl -v`
/// ("built for x86_64-msys-thread-multi"). Sous Windows, latexmk lancé par un tel Perl écrit des
/// chemins `/c/Users/...` dans `BIBINPUTS`, que BibTeX natif (MiKTeX, TeX Live) ne sait pas lire :
/// toute bibliographie échoue (« I couldn't open database file »). Un tel Perl est donc écarté.
pub fn is_posix_emulation_perl(perl_v_out: &str) -> bool {
    let re = regex::Regex::new(r"built for \S*-(msys|cygwin)").unwrap();
    re.is_match(perl_v_out)
}

/// `tectonic --version` : "Tectonic 0.17.0".
pub fn parse_tectonic_version(out: &str) -> Option<String> {
    let re = regex::Regex::new(r"(?i)tectonic\s+(\d+\.\d+\.\d+)").unwrap();
    re.captures(out).map(|c| c[1].to_string())
}

/// `<x> --version` générique : premier numéro de version.
pub fn parse_generic_version(out: &str) -> Option<String> {
    let re = regex::Regex::new(r"(\d+\.\d+(?:\.\d+)?)").unwrap();
    re.captures(out.lines().next().unwrap_or(""))
        .map(|c| c[1].to_string())
}

/// Cache de détection (`env-cache.json`, TEX-02).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvCache {
    pub path_var: String,
    pub bin_dir_setting: Option<String>,
    /// (exécutable, mtime ms) pris en compte.
    pub stamps: Vec<(String, i64)>,
    pub report: EnvReport,
}

pub fn exe_stamp(p: &Path) -> i64 {
    std::fs::metadata(p)
        .ok()
        .map(|m| crate::files::mtime_ms(&m))
        .unwrap_or(-1)
}

impl EnvCache {
    pub fn is_valid(&self, path_var: &str, bin_dir_setting: Option<&str>) -> bool {
        self.path_var == path_var
            && self.bin_dir_setting.as_deref() == bin_dir_setting
            && self
                .stamps
                .iter()
                .all(|(p, t)| exe_stamp(Path::new(p)) == *t)
    }
}

/// Sondes et rapport complet.
pub struct DetectInputs {
    pub bin_dir_setting: Option<PathBuf>,
    pub perl_setting: Option<PathBuf>,
    pub tools_dir: PathBuf,
    pub distribution_pref: String,
    pub hardware: HardwareInfo,
    pub ollama_host: String,
}

/// Calcule la distribution à partir des outils trouvés et des sondes.
pub async fn probe_distribution(inp: &DetectInputs, loc: &Located) -> TexDistribution {
    let mut tex = TexDistribution::none();
    tex.bin_dir = loc.bin_dir.as_deref().map(crate::files::paths::display_abs);
    tex.tools = loc
        .tools
        .iter()
        .map(|(k, v)| (*k, crate::files::paths::display_abs(v)))
        .collect();
    // Sondes en parallèle : moteur, perl, tectonic.
    let engine = loc
        .tools
        .get(&TexTool::Pdflatex)
        .or_else(|| loc.tools.get(&TexTool::Xelatex))
        .cloned();
    let tlperl = loc.bin_dir.as_ref().and_then(|b| tlperl_from_bin(b));
    let mut perl_candidate = inp
        .perl_setting
        .clone()
        .filter(|p| p.is_file())
        .or_else(|| find_in_path("perl", None))
        .or_else(|| tlperl.clone());
    let tectonic = loc.tools.get(&TexTool::Tectonic).cloned();
    let (engine_out, perl_out, tect_out) = tokio::join!(
        async {
            match &engine {
                Some(e) => crate::proc::run_probe(e, &["--version"], PROBE_TIMEOUT).await,
                None => None,
            }
        },
        async {
            match &perl_candidate {
                Some(p) => crate::proc::run_probe(p, &["-v"], PROBE_TIMEOUT).await,
                None => None,
            }
        },
        async {
            match &tectonic {
                Some(t) => crate::proc::run_probe(t, &["--version"], PROBE_TIMEOUT).await,
                None => None,
            }
        }
    );
    if let Some((_, out)) = &engine_out
        && let Some(v) = parse_engine_version(out)
    {
        tex.kind = v.kind;
        tex.year = v.year;
        tex.version = v.version;
    } else if engine.is_some() {
        tex.kind = TexDistributionKind::Texlive;
    }
    // Perl MSYS ou Cygwin sous Windows : écarté, repli sur le tlperl de TeX Live s'il existe,
    // sinon recette directe (sans Perl).
    let mut perl_out = perl_out;
    if cfg!(windows)
        && let Some((_, out)) = &perl_out
        && is_posix_emulation_perl(out)
    {
        log::warn!(
            "Perl d'émulation POSIX écarté pour latexmk : {:?}",
            perl_candidate.as_deref()
        );
        perl_out = None;
        perl_candidate = tlperl.filter(|t| Some(t) != perl_candidate.as_ref());
        if let Some(t) = &perl_candidate {
            perl_out = crate::proc::run_probe(t, &["-v"], PROBE_TIMEOUT).await;
        }
    }
    if let Some((Some(0), out)) = &perl_out
        && parse_perl_version(out).is_some()
        && let Some(p) = &perl_candidate
    {
        tex.perl_usable = true;
        tex.tools
            .insert(TexTool::Perl, crate::files::paths::display_abs(p));
    }
    // latexmk sous MiKTeX sans Perl : indisponible (section 2).
    if let Some((_, out)) = &tect_out {
        tex.tectonic_version = parse_tectonic_version(out);
    }
    if tex.kind == TexDistributionKind::None && tectonic.is_some() {
        tex.kind = TexDistributionKind::TectonicOnly;
    }
    if tex.kind == TexDistributionKind::Miktex {
        tex.miktex_auto_install =
            miktex::read_auto_install(loc.tools.get(&TexTool::Initexmf).map(|p| p.as_path())).await;
    }
    tex
}

/// `<texlive>\tlpkg\tlperl\bin\perl.exe` à partir de `<texlive>\bin\windows`.
pub fn tlperl_from_bin(bin: &Path) -> Option<PathBuf> {
    let root = bin.parent()?.parent()?;
    let p = root
        .join("tlpkg")
        .join("tlperl")
        .join("bin")
        .join(if cfg!(windows) { "perl.exe" } else { "perl" });
    p.is_file().then_some(p)
}

fn link(label: &str, url: &str) -> EnvAction {
    EnvAction::Link {
        label: label.into(),
        url: url.into(),
    }
}
fn command(label: &str, c: EnvCommand) -> EnvAction {
    EnvAction::Command {
        label: label.into(),
        command: c,
    }
}

pub const URL_MIKTEX: &str = "https://miktex.org/download";
pub const URL_TEXLIVE: &str = "https://tug.org/texlive/windows.html";
pub const URL_OLLAMA: &str = "https://ollama.com/download";
pub const URL_CLAUDE: &str = "https://docs.claude.com/en/docs/claude-code/setup";
pub const URL_CODEX: &str = "https://github.com/openai/codex";
pub const URL_GIT: &str = "https://git-scm.com/download/win";
pub const URL_PWSH: &str = "https://aka.ms/powershell";

fn item(id: EnvComponentId, state: EnvState, label: &str) -> EnvItem {
    EnvItem {
        id,
        state,
        label: label.into(),
        version: None,
        path: None,
        detail: None,
        actions: vec![],
    }
}

pub fn checking_items() -> Vec<EnvItem> {
    use EnvComponentId::*;
    [
        (TexDistribution, "Distribution TeX"),
        (Latexmk, "latexmk"),
        (Perl, "Perl pour latexmk"),
        (Engines, "Moteurs"),
        (Biber, "biber"),
        (Synctex, "synctex"),
        (Tectonic, "Tectonic"),
        (Ollama, "Ollama"),
        (Claude, "Claude Code"),
        (Codex, "Codex"),
        (Git, "Git"),
        (Pwsh, "PowerShell 7"),
        (Hardware, "Matériel"),
    ]
    .into_iter()
    .map(|(id, l)| item(id, EnvState::Checking, l))
    .collect()
}

/// Lignes TeX du rapport (planche 2).
pub fn tex_items(tex: &TexDistribution) -> Vec<EnvItem> {
    use EnvComponentId as C;
    let path_of = |t: TexTool| tex.tools.get(&t).cloned();
    let mut out = Vec::new();
    let mut dist = item(C::TexDistribution, EnvState::Found, "Distribution TeX");
    match tex.kind {
        TexDistributionKind::Texlive => {
            dist.label = match tex.year {
                Some(y) => format!("TeX Live {y}"),
                None => "TeX Live".into(),
            };
            dist.version = tex.version.clone();
            dist.path = tex.bin_dir.clone();
        }
        TexDistributionKind::Miktex => {
            dist.label = "MiKTeX".into();
            dist.version = tex.version.clone();
            dist.path = tex.bin_dir.clone();
            if tex.miktex_auto_install != Some(MiktexAutoInstall::Yes) {
                dist.state = EnvState::Warning;
                dist.detail =
                    Some("Installation automatique des paquets manquants désactivée.".into());
                dist.actions.push(command(
                    "Activer l'installation automatique",
                    EnvCommand::MiktexAutoInstall,
                ));
            }
        }
        TexDistributionKind::TectonicOnly => {
            dist.state = EnvState::Warning;
            dist.label = "Tectonic seul".into();
            dist.detail = Some("XeTeX uniquement ; pdfLaTeX et LuaLaTeX indisponibles.".into());
            dist.actions = vec![
                link("Installer MiKTeX", URL_MIKTEX),
                link("Installer TeX Live", URL_TEXLIVE),
            ];
        }
        TexDistributionKind::None => {
            dist.state = EnvState::Missing;
            dist.detail = Some("Aucune distribution TeX trouvée. Installez MiKTeX ou TeX Live, ou utilisez Tectonic (XeTeX uniquement, environ 20 Mo).".into());
            dist.actions = vec![
                command("Utiliser Tectonic", EnvCommand::TectonicDownload),
                link("Installer MiKTeX", URL_MIKTEX),
                link("Installer TeX Live", URL_TEXLIVE),
                command("Indiquer un chemin", EnvCommand::SetTexPath),
            ];
        }
    }
    out.push(dist);
    let has_dist = matches!(
        tex.kind,
        TexDistributionKind::Texlive | TexDistributionKind::Miktex
    );
    // latexmk
    let mut lmk = item(C::Latexmk, EnvState::Missing, "latexmk");
    if let Some(p) = path_of(TexTool::Latexmk) {
        lmk.path = Some(p);
        if tex.perl_usable {
            lmk.state = EnvState::Found;
        } else {
            lmk.state = EnvState::Warning;
            lmk.detail = Some("Perl introuvable : recette directe utilisée.".into());
        }
    } else if has_dist {
        lmk.detail = Some("latexmk absent : recette directe utilisée.".into());
    }
    out.push(lmk);
    // Perl
    let mut perl = item(
        C::Perl,
        if tex.perl_usable {
            EnvState::Found
        } else {
            EnvState::Missing
        },
        "Perl pour latexmk",
    );
    perl.path = path_of(TexTool::Perl);
    if !tex.perl_usable && has_dist {
        perl.state = EnvState::Warning;
        perl.detail = Some("Perl introuvable : recette directe utilisée.".into());
    }
    out.push(perl);
    // Moteurs
    let engines: Vec<&str> = [TexTool::Pdflatex, TexTool::Xelatex, TexTool::Lualatex]
        .into_iter()
        .filter(|t| tex.tools.contains_key(t))
        .map(|t| t.exe_name())
        .collect();
    let mut eng = item(
        C::Engines,
        if engines.len() == 3 {
            EnvState::Found
        } else if engines.is_empty() {
            EnvState::Missing
        } else {
            EnvState::Warning
        },
        "Moteurs",
    );
    eng.detail = Some(if engines.is_empty() {
        "Aucun moteur trouvé.".into()
    } else {
        engines.join(", ")
    });
    out.push(eng);
    for (t, id) in [(TexTool::Biber, C::Biber), (TexTool::Synctex, C::Synctex)] {
        let mut it = item(
            id,
            if tex.tools.contains_key(&t) {
                EnvState::Found
            } else {
                EnvState::Missing
            },
            t.exe_name(),
        );
        it.path = path_of(t);
        if t == TexTool::Synctex && it.state == EnvState::Missing {
            it.state = EnvState::Warning;
            it.detail = Some(
                "Index SyncTeX natif utilisé ; le repli en ligne de commande est indisponible."
                    .into(),
            );
        }
        out.push(it);
    }
    let mut tect = item(
        C::Tectonic,
        if tex.tools.contains_key(&TexTool::Tectonic) {
            EnvState::Found
        } else {
            EnvState::Missing
        },
        "Tectonic",
    );
    tect.version = tex.tectonic_version.clone();
    tect.path = path_of(TexTool::Tectonic);
    if tect.state == EnvState::Missing {
        tect.detail = Some("Télécharger (environ 20 Mo)".into());
        tect.actions
            .push(command("Télécharger", EnvCommand::TectonicDownload));
    }
    out.push(tect);
    out
}

/// Ligne pour un outil en ligne de commande (`claude`, `codex`, `git`, `pwsh`).
pub async fn cli_item(
    id: EnvComponentId,
    label: &str,
    exe: Option<PathBuf>,
    missing_link: (&str, &str),
) -> EnvItem {
    let mut it = item(id, EnvState::Missing, label);
    match exe {
        Some(p) => {
            it.state = EnvState::Found;
            it.path = Some(crate::files::paths::display_abs(&p));
            if let Some((_, out)) = crate::proc::run_probe(&p, &["--version"], PROBE_TIMEOUT).await
            {
                it.version = parse_generic_version(&out);
            }
        }
        None => {
            it.detail = Some(format!("{} introuvable dans le PATH.", label));
            it.actions.push(link(missing_link.0, missing_link.1));
        }
    }
    it
}

pub fn hardware_item(h: &HardwareInfo) -> EnvItem {
    let mut it = item(EnvComponentId::Hardware, EnvState::Found, "Matériel");
    let gib = |b: u64| b as f64 / (1024.0 * 1024.0 * 1024.0);
    let gpu = h
        .gpus
        .iter()
        .max_by_key(|g| g.dedicated_vram_bytes)
        .map(|g| format!(", {} ({:.0} Go)", g.name, gib(g.dedicated_vram_bytes)))
        .unwrap_or_default();
    it.detail = Some(format!(
        "{:.0} Go de RAM{gpu} ; préréglage recommandé : {}",
        gib(h.ram_bytes),
        match h.recommended_preset {
            PerformancePreset::Desktop => "Bureau",
            PerformancePreset::Portable => "Portable",
        }
    ));
    it
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    struct FakeFs {
        files: HashSet<PathBuf>,
    }
    impl Fs for FakeFs {
        fn is_file(&self, p: &Path) -> bool {
            self.files.contains(p)
        }
        fn is_dir(&self, p: &Path) -> bool {
            self.files.iter().any(|f| f.starts_with(p) && f != p)
        }
    }

    fn exe(name: &str) -> String {
        if cfg!(windows) {
            format!("{name}.exe")
        } else {
            name.to_string()
        }
    }

    #[test]
    fn locate_order() {
        let tl = PathBuf::from("/opt/texlive/2026/bin/x86_64-linux");
        let mk = PathBuf::from("/opt/miktex/bin");
        let custom = PathBuf::from("/custom/bin");
        let tools = PathBuf::from("/data/tools");
        let mut files: HashSet<PathBuf> = HashSet::new();
        for d in [&tl, &mk, &custom] {
            files.insert(d.join(exe("pdflatex")));
        }
        files.insert(tl.join(exe("latexmk")));
        files.insert(tools.join("tectonic").join(exe("tectonic")));
        let fs = FakeFs { files };
        let empty = std::ffi::OsString::new();
        // (3) emplacements connus, dans l'ordre.
        let l = locate(&fs, None, Some(&empty), &[tl.clone(), mk.clone()], &tools);
        assert_eq!(l.bin_dir.as_ref(), Some(&tl));
        assert!(l.tools.contains_key(&TexTool::Latexmk));
        assert_eq!(
            l.tools.get(&TexTool::Tectonic),
            Some(&tools.join("tectonic").join(exe("tectonic")))
        );
        // (2) PATH avant les emplacements connus.
        let path = std::env::join_paths([mk.clone()]).unwrap();
        let l = locate(&fs, None, Some(&path), std::slice::from_ref(&tl), &tools);
        assert_eq!(l.bin_dir.as_ref(), Some(&mk));
        // (1) tex.binDir en premier.
        let l = locate(
            &fs,
            Some(&custom),
            Some(&path),
            std::slice::from_ref(&tl),
            &tools,
        );
        assert_eq!(l.bin_dir.as_ref(), Some(&custom));
        // Rien.
        let fs2 = FakeFs {
            files: HashSet::new(),
        };
        let l = locate(&fs2, None, Some(&empty), &[tl], &tools);
        assert_eq!(l, Located::default());
    }

    #[test]
    fn version_parsing() {
        let tl = "pdfTeX 3.141592653-2.6-1.40.28 (TeX Live 2026)\nkpathsea version 6.4.2\nCopyright 2026 Han The Thanh (pdfTeX) et al.";
        assert_eq!(
            parse_engine_version(tl).unwrap(),
            VersionInfo {
                kind: TexDistributionKind::Texlive,
                year: Some(2026),
                version: Some("TeX Live 2026".into())
            }
        );
        let mk = "MiKTeX-pdfTeX 4.22 (MiKTeX 25.4)\n© 1982 D. E. Knuth, © 1996-2025 Hàn Thế Thành\nTeX is a trademark of the American Mathematical Society.";
        let v = parse_engine_version(mk).unwrap();
        assert_eq!(
            (v.kind, v.version.as_deref()),
            (TexDistributionKind::Miktex, Some("25.4"))
        );
        let deb = "pdfTeX 3.141592653-2.6-1.40.25 (TeX Live 2023/Debian)\n";
        assert_eq!(parse_engine_version(deb).unwrap().year, Some(2023));
        assert_eq!(
            parse_perl_version(
                "\nThis is perl 5, version 38, subversion 2 (v5.38.2) built for x86_64"
            ),
            Some("5.38.2".into())
        );
        // Perl de Git pour Windows (MSYS) ou Cygwin : écarté ; Strawberry, tlperl, Linux : gardés.
        let v = |b: &str| {
            format!("\nThis is perl 5, version 38, subversion 2 (v5.38.2) built for {b}\n")
        };
        assert!(is_posix_emulation_perl(&v("x86_64-msys-thread-multi")));
        assert!(is_posix_emulation_perl(&v("x86_64-cygwin-threads-multi")));
        assert!(!is_posix_emulation_perl(&v("MSWin32-x64-multi-thread")));
        assert!(!is_posix_emulation_perl(&v(
            "x86_64-linux-gnu-thread-multi"
        )));
        assert_eq!(
            parse_tectonic_version("Tectonic 0.17.0"),
            Some("0.17.0".into())
        );
        assert_eq!(
            parse_generic_version("2.1.29 (Claude Code)"),
            Some("2.1.29".into())
        );
        assert_eq!(
            parse_generic_version("git version 2.51.0.windows.1"),
            Some("2.51.0".into())
        );
    }

    #[test]
    fn report_rows_for_states() {
        let mut tex = TexDistribution::none();
        let rows = tex_items(&tex);
        assert_eq!(rows[0].state, EnvState::Missing);
        assert!(rows[0].actions.iter().any(|a| matches!(
            a,
            EnvAction::Command {
                command: EnvCommand::TectonicDownload,
                ..
            }
        )));
        tex.kind = TexDistributionKind::Miktex;
        tex.tools
            .insert(TexTool::Latexmk, "C:/m/latexmk.exe".into());
        tex.tools
            .insert(TexTool::Pdflatex, "C:/m/pdflatex.exe".into());
        let rows = tex_items(&tex);
        let lmk = rows
            .iter()
            .find(|r| r.id == EnvComponentId::Latexmk)
            .unwrap();
        assert_eq!(lmk.state, EnvState::Warning);
        assert_eq!(
            lmk.detail.as_deref(),
            Some("Perl introuvable : recette directe utilisée.")
        );
        let ser = serde_json::to_value(&rows[0].actions[0]).unwrap();
        assert_eq!(ser["type"], "command");
        assert_eq!(ser["command"], "miktexAutoInstall");
    }
}
