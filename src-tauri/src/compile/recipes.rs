// SPDX-License-Identifier: GPL-3.0-or-later
//! Recettes (CMP-01, CMP-12) : construction des lignes de commande et disponibilité.

use std::ffi::OsString;
use std::path::PathBuf;

use crate::ipc::types::*;

pub const PERL_MISSING: &str =
    "Perl introuvable : latexmk ne peut pas s'exécuter. Recette directe utilisée.";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    Pdf,
    Xe,
    Lua,
}

pub fn family(r: RecipeId) -> Option<Family> {
    match r {
        RecipeId::LatexmkPdf | RecipeId::DirectPdf => Some(Family::Pdf),
        RecipeId::LatexmkXe | RecipeId::DirectXe => Some(Family::Xe),
        RecipeId::LatexmkLua | RecipeId::DirectLua => Some(Family::Lua),
        RecipeId::Tectonic => None,
    }
}

pub fn is_latexmk(r: RecipeId) -> bool {
    matches!(
        r,
        RecipeId::LatexmkPdf | RecipeId::LatexmkXe | RecipeId::LatexmkLua
    )
}

pub fn is_direct(r: RecipeId) -> bool {
    matches!(
        r,
        RecipeId::DirectPdf | RecipeId::DirectXe | RecipeId::DirectLua
    )
}

pub fn engine_tool(f: Family) -> TexTool {
    match f {
        Family::Pdf => TexTool::Pdflatex,
        Family::Xe => TexTool::Xelatex,
        Family::Lua => TexTool::Lualatex,
    }
}

pub fn latexmk_of(f: Family) -> RecipeId {
    match f {
        Family::Pdf => RecipeId::LatexmkPdf,
        Family::Xe => RecipeId::LatexmkXe,
        Family::Lua => RecipeId::LatexmkLua,
    }
}

pub fn direct_of(f: Family) -> RecipeId {
    match f {
        Family::Pdf => RecipeId::DirectPdf,
        Family::Xe => RecipeId::DirectXe,
        Family::Lua => RecipeId::DirectLua,
    }
}

fn label(r: RecipeId) -> &'static str {
    match r {
        RecipeId::LatexmkPdf => "latexmk (pdfLaTeX)",
        RecipeId::LatexmkXe => "latexmk (XeLaTeX)",
        RecipeId::LatexmkLua => "latexmk (LuaLaTeX)",
        RecipeId::DirectPdf => "pdfLaTeX (direct)",
        RecipeId::DirectXe => "XeLaTeX (direct)",
        RecipeId::DirectLua => "LuaLaTeX (direct)",
        RecipeId::Tectonic => "Tectonic (XeTeX)",
    }
}

fn engine_kind(r: RecipeId) -> RecipeEngine {
    match family(r) {
        Some(Family::Pdf) => RecipeEngine::Pdflatex,
        Some(Family::Xe) => RecipeEngine::Xelatex,
        Some(Family::Lua) => RecipeEngine::Lualatex,
        None => RecipeEngine::XetexTectonic,
    }
}

/// Raison d'indisponibilité, `None` si la recette est utilisable.
pub fn unavailable_reason(r: RecipeId, tex: &TexDistribution) -> Option<String> {
    let has = |t: TexTool| tex.tools.contains_key(&t);
    if r == RecipeId::Tectonic {
        return (!has(TexTool::Tectonic)).then(|| "Tectonic n'est pas installé.".to_string());
    }
    let f = family(r).unwrap();
    let eng = engine_tool(f);
    if !has(eng) {
        return Some(format!("{} introuvable.", eng.exe_name()));
    }
    if is_latexmk(r) {
        if !has(TexTool::Latexmk) {
            return Some("latexmk introuvable. Recette directe utilisée.".into());
        }
        if !tex.perl_usable {
            return Some(PERL_MISSING.into());
        }
    }
    None
}

/// Paramètres de construction d'une commande.
#[derive(Debug, Clone)]
pub struct CmdParams<'a> {
    pub recipe: RecipeId,
    pub tex: &'a TexDistribution,
    /// Nom du fichier racine (sans dossier), ex. `main.tex`.
    pub root_file: &'a str,
    /// Dossier de sortie relatif au dossier de la racine.
    pub out_dir: &'a str,
    pub trusted: bool,
    pub shell_escape: bool,
    pub extra_args: &'a [String],
    pub miktex_enable_installer: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Cmd {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl Cmd {
    pub fn preview(&self) -> String {
        crate::proc::spawn::preview(&self.program, &self.args)
    }
    pub fn args_str(&self) -> Vec<String> {
        self.args
            .iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }
}

fn tool_path(tex: &TexDistribution, t: TexTool) -> PathBuf {
    tex.tools
        .get(&t)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(t.exe_name()))
}

fn shell_flag(p: &CmdParams<'_>) -> &'static str {
    if p.trusted && p.shell_escape {
        "-shell-escape"
    } else {
        "-no-shell-escape"
    }
}

/// Argument du fichier racine : un nom commençant par `-` serait lu comme une option par latexmk
/// (`-pdflatex=<commande>`) ou par les moteurs ; il est alors préfixé par `./` (I-3 de la revue).
pub fn root_arg(root_file: &str) -> OsString {
    if root_file.starts_with('-') {
        format!("./{root_file}").into()
    } else {
        root_file.into()
    }
}

/// Options supplémentaires admises en mode restreint (PRJ-06) : liste blanche d'options sans effet
/// d'exécution. Tout le reste (`-e`, `-r`, `-pdflatex=`, `-latex=`, `-*shell-escape`,
/// `-enable-write18`, `-Z`, `--untrusted`, arguments positionnels...) est écarté.
const RESTRICTED_FLAGS: &[&str] = &[
    "silent",
    "quiet",
    "verbose",
    "f",
    "g",
    "gg",
    "recorder",
    "norecorder",
    "time",
    "halt-on-error",
    "file-line-error",
    "no-file-line-error",
    "8bit",
    "bibtex",
    "bibtex-",
    "nobibtex",
    "bibtex-cond",
    "bibtex-cond1",
    "cd",
    "cd-",
    "draftmode",
];
const RESTRICTED_VALUED: &[&str] = &["interaction", "synctex"];

fn allowed_when_restricted(arg: &str) -> bool {
    let Some(body) = arg.strip_prefix("--").or_else(|| arg.strip_prefix('-')) else {
        return false;
    };
    match body.split_once('=') {
        None => RESTRICTED_FLAGS.contains(&body),
        Some((k, v)) => {
            RESTRICTED_VALUED.contains(&k)
                && !v.is_empty()
                && v.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
        }
    }
}

/// Filtre `compile.extraArgs` : tout est conservé si le dossier est approuvé ; sinon seules les
/// options de la liste blanche passent. Renvoie `(conservés, écartés)`.
pub fn sanitize_extra_args(extra: &[String], trusted: bool) -> (Vec<String>, Vec<String>) {
    if trusted {
        return (extra.to_vec(), vec![]);
    }
    extra
        .iter()
        .cloned()
        .partition(|a| allowed_when_restricted(a))
}

/// Commande de l'outil principal d'une recette (latexmk, Tectonic, ou une passe directe).
pub fn main_command(p: &CmdParams<'_>) -> Cmd {
    let r = p.recipe;
    let mut args: Vec<OsString> = Vec::new();
    if is_latexmk(r) {
        args.push(
            match family(r).unwrap() {
                Family::Pdf => "-pdf",
                Family::Xe => "-xelatex",
                Family::Lua => "-lualatex",
            }
            .into(),
        );
        args.push("-synctex=1".into());
        args.push("-interaction=nonstopmode".into());
        args.push("-file-line-error".into());
        args.push(format!("-outdir={}", p.out_dir).into());
        if !p.trusted {
            args.push("-norc".into());
        }
        args.push(shell_flag(p).into());
        args.extend(p.extra_args.iter().map(OsString::from));
        args.push(root_arg(p.root_file));
        return Cmd {
            program: tool_path(p.tex, TexTool::Latexmk),
            args,
        };
    }
    if r == RecipeId::Tectonic {
        args.extend(
            [
                "-X",
                "compile",
                "--synctex",
                "--keep-logs",
                "--keep-intermediates",
                "--outdir",
            ]
            .map(OsString::from),
        );
        args.push(p.out_dir.into());
        if !p.trusted {
            args.push("--untrusted".into());
        } else if p.shell_escape {
            args.push("-Z".into());
            args.push("shell-escape".into());
        }
        args.extend(p.extra_args.iter().map(OsString::from));
        args.push(root_arg(p.root_file));
        return Cmd {
            program: tool_path(p.tex, TexTool::Tectonic),
            args,
        };
    }
    let f = family(r).unwrap();
    args.push("-synctex=1".into());
    args.push("-interaction=nonstopmode".into());
    args.push("-file-line-error".into());
    args.push(format!("-output-directory={}", p.out_dir).into());
    args.push(shell_flag(p).into());
    if p.miktex_enable_installer && p.tex.kind == TexDistributionKind::Miktex {
        args.push("--enable-installer".into());
    }
    args.extend(p.extra_args.iter().map(OsString::from));
    args.push(root_arg(p.root_file));
    Cmd {
        program: tool_path(p.tex, engine_tool(f)),
        args,
    }
}

/// `latexmk -c -outdir=<outDir> <racine>` (nettoyage, CMP-03).
pub fn latexmk_clean(p: &CmdParams<'_>) -> Cmd {
    let mut args: Vec<OsString> = vec!["-c".into(), format!("-outdir={}", p.out_dir).into()];
    if !p.trusted {
        args.push("-norc".into());
    }
    args.push(root_arg(p.root_file));
    Cmd {
        program: tool_path(p.tex, TexTool::Latexmk),
        args,
    }
}

/// Biber ou BibTeX sur `<outDir>/<racine>` (F8).
pub fn bib_command(tex: &TexDistribution, biber: bool, out_dir: &str, stem: &str) -> Cmd {
    let target = format!("{}/{}", out_dir.trim_end_matches(['/', '\\']), stem);
    if biber {
        Cmd {
            program: tool_path(tex, TexTool::Biber),
            args: vec![target.into()],
        }
    } else {
        Cmd {
            program: tool_path(tex, TexTool::Bibtex),
            args: vec![target.into()],
        }
    }
}

pub fn makeindex_command(tex: &TexDistribution, out_dir: &str, stem: &str) -> Cmd {
    let base = format!("{}/{}", out_dir.trim_end_matches(['/', '\\']), stem);
    Cmd {
        program: tool_path(tex, TexTool::Makeindex),
        args: vec![format!("{base}.idx").into()],
    }
}

/// Table des recettes avec disponibilité.
pub fn list(tex: &TexDistribution, out_dir: &str) -> Vec<Recipe> {
    RecipeId::ALL
        .into_iter()
        .map(|r| {
            let reason = unavailable_reason(r, tex);
            let p = CmdParams {
                recipe: r,
                tex,
                root_file: "main.tex",
                out_dir,
                trusted: true,
                shell_escape: false,
                extra_args: &[],
                miktex_enable_installer: false,
            };
            let c = main_command(&p);
            let prog = c.program.to_string_lossy();
            let base = prog.rsplit(['/', '\\']).next().unwrap_or(&prog);
            let name = base.strip_suffix(".exe").unwrap_or(base).to_string();
            let mut preview = name;
            for a in c.args_str() {
                preview.push(' ');
                preview.push_str(&crate::proc::spawn::quote_windows_arg(&a));
            }
            Recipe {
                id: r,
                label: label(r).into(),
                engine: engine_kind(r),
                available: reason.is_none(),
                unavailable_reason: reason,
                command_preview: preview,
            }
        })
        .collect()
}

/// Recette effective : magique, puis réglage, avec replis (3.6, PRJ-03).
/// Renvoie (recette, issue d'un commentaire magique).
pub fn choose(
    setting: RecipeId,
    magic: Option<texmeta::TexProgram>,
    tex: &TexDistribution,
) -> (RecipeId, bool) {
    let ok = |r: RecipeId| unavailable_reason(r, tex).is_none();
    let fallback = |r: RecipeId| -> RecipeId {
        if ok(r) {
            return r;
        }
        if let Some(f) = family(r) {
            if ok(direct_of(f)) {
                return direct_of(f);
            }
            if ok(latexmk_of(f)) {
                return latexmk_of(f);
            }
        }
        if ok(RecipeId::Tectonic) {
            return RecipeId::Tectonic;
        }
        for f in [Family::Pdf, Family::Xe, Family::Lua] {
            if ok(latexmk_of(f)) {
                return latexmk_of(f);
            }
            if ok(direct_of(f)) {
                return direct_of(f);
            }
        }
        r
    };
    if let Some(m) = magic {
        use texmeta::TexProgram as P;
        let wanted = match m {
            P::Pdflatex | P::Latex => latexmk_of(Family::Pdf),
            P::Xelatex => latexmk_of(Family::Xe),
            P::Lualatex => latexmk_of(Family::Lua),
            P::Tectonic => RecipeId::Tectonic,
        };
        return (fallback(wanted), true);
    }
    (fallback(setting), false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn texlive(perl: bool) -> TexDistribution {
        let mut tools = BTreeMap::new();
        for t in [
            TexTool::Latexmk,
            TexTool::Pdflatex,
            TexTool::Xelatex,
            TexTool::Lualatex,
            TexTool::Biber,
            TexTool::Bibtex,
        ] {
            tools.insert(
                t,
                format!("C:\\texlive\\2026\\bin\\windows\\{}.exe", t.exe_name()),
            );
        }
        TexDistribution {
            kind: TexDistributionKind::Texlive,
            tools,
            perl_usable: perl,
            ..TexDistribution::none()
        }
    }

    fn params<'a>(
        r: RecipeId,
        tex: &'a TexDistribution,
        trusted: bool,
        se: bool,
        extra: &'a [String],
    ) -> CmdParams<'a> {
        CmdParams {
            recipe: r,
            tex,
            root_file: "Mémoire 2026.tex",
            out_dir: ".build",
            trusted,
            shell_escape: se,
            extra_args: extra,
            miktex_enable_installer: false,
        }
    }

    #[test]
    fn latexmk_lines() {
        let tex = texlive(true);
        let extra = vec!["-silent".to_string()];
        let c = main_command(&params(RecipeId::LatexmkPdf, &tex, true, false, &extra));
        assert_eq!(
            c.args_str(),
            vec![
                "-pdf",
                "-synctex=1",
                "-interaction=nonstopmode",
                "-file-line-error",
                "-outdir=.build",
                "-no-shell-escape",
                "-silent",
                "Mémoire 2026.tex"
            ]
        );
        assert!(c.program.to_string_lossy().ends_with("latexmk.exe"));
        let c = main_command(&params(RecipeId::LatexmkXe, &tex, false, true, &[]));
        assert_eq!(
            c.args_str(),
            vec![
                "-xelatex",
                "-synctex=1",
                "-interaction=nonstopmode",
                "-file-line-error",
                "-outdir=.build",
                "-norc",
                "-no-shell-escape",
                "Mémoire 2026.tex"
            ]
        );
        let c = main_command(&params(RecipeId::LatexmkLua, &tex, true, true, &[]));
        assert!(c.args_str().contains(&"-shell-escape".to_string()));
        // Aperçu : l'argument avec espace est entre guillemets (proc gère l'échappement).
        assert!(c.preview().ends_with("\"Mémoire 2026.tex\""));
    }

    /// I-3 : une racine nommée comme une option n'est pas interprétée par latexmk ou le moteur.
    #[test]
    fn root_named_like_an_option() {
        let tex = texlive(true);
        for r in [RecipeId::LatexmkPdf, RecipeId::DirectPdf] {
            let mut p = params(r, &tex, false, false, &[]);
            p.root_file = "-pdflatex=calc %O %S.tex";
            let a = main_command(&p).args_str();
            assert_eq!(a.last().unwrap(), "./-pdflatex=calc %O %S.tex");
            assert!(!a.iter().any(|x| x.starts_with("-pdflatex=")));
            let c = latexmk_clean(&p).args_str();
            assert_eq!(c.last().unwrap(), "./-pdflatex=calc %O %S.tex");
        }
        assert_eq!(root_arg("main.tex"), OsString::from("main.tex"));
    }

    /// B-2 : options supplémentaires en mode restreint.
    #[test]
    fn restricted_extra_args() {
        let hostile: Vec<String> = [
            "-pdflatex=cmd /c calc & rem %O %S",
            "-e",
            "$pdflatex='calc'",
            "-r",
            "evil.rc",
            "-shell-escape",
            "--shell-escape",
            "-enable-write18",
            "-latex=x",
            "-xelatex=x",
            "-lualatex=x",
            "-Z",
            "shell-escape",
            "--untrusted",
            "-usepretex=\\input{x}",
            "-interaction=x;y",
            "autre.tex",
        ]
        .map(String::from)
        .to_vec();
        let (kept, dropped) = sanitize_extra_args(&hostile, false);
        assert!(kept.is_empty(), "{kept:?}");
        assert_eq!(dropped.len(), hostile.len());
        let ok: Vec<String> = ["-silent", "-interaction=batchmode", "--halt-on-error", "-f"]
            .map(String::from)
            .to_vec();
        assert_eq!(sanitize_extra_args(&ok, false).0, ok);
        // Dossier approuvé : rien n'est filtré.
        assert_eq!(sanitize_extra_args(&hostile, true).0, hostile);
        // La ligne restreinte garde -norc et -no-shell-escape en dernier mot.
        let tex = texlive(true);
        let (kept, _) = sanitize_extra_args(&hostile, false);
        let a = main_command(&params(RecipeId::LatexmkPdf, &tex, false, true, &kept)).args_str();
        assert!(a.contains(&"-norc".to_string()));
        assert!(!a.iter().any(|x| x == "-shell-escape"));
    }

    #[test]
    fn tectonic_and_direct_lines() {
        let mut tex = texlive(true);
        tex.tools.insert(TexTool::Tectonic, "/t/tectonic".into());
        let c = main_command(&params(RecipeId::Tectonic, &tex, false, true, &[]));
        assert_eq!(
            c.args_str(),
            vec![
                "-X",
                "compile",
                "--synctex",
                "--keep-logs",
                "--keep-intermediates",
                "--outdir",
                ".build",
                "--untrusted",
                "Mémoire 2026.tex"
            ]
        );
        let c = main_command(&params(RecipeId::Tectonic, &tex, true, true, &[]));
        assert!(c.args_str().windows(2).any(|w| w == ["-Z", "shell-escape"]));
        let c = main_command(&params(RecipeId::DirectXe, &tex, true, false, &[]));
        assert_eq!(
            c.args_str(),
            vec![
                "-synctex=1",
                "-interaction=nonstopmode",
                "-file-line-error",
                "-output-directory=.build",
                "-no-shell-escape",
                "Mémoire 2026.tex"
            ]
        );
        assert!(c.program.to_string_lossy().ends_with("xelatex.exe"));
        let b = bib_command(&tex, true, ".build", "main");
        assert_eq!(b.args_str(), vec![".build/main"]);
        assert_eq!(
            latexmk_clean(&params(RecipeId::LatexmkPdf, &tex, true, false, &[])).args_str(),
            vec!["-c", "-outdir=.build", "Mémoire 2026.tex"]
        );
    }

    #[test]
    fn availability_and_choice() {
        let tex = texlive(false);
        let list = list(&tex, ".build");
        let lmk = list.iter().find(|r| r.id == RecipeId::LatexmkPdf).unwrap();
        assert!(!lmk.available);
        assert_eq!(lmk.unavailable_reason.as_deref(), Some(PERL_MISSING));
        assert!(
            list.iter()
                .find(|r| r.id == RecipeId::DirectPdf)
                .unwrap()
                .available
        );
        assert_eq!(
            list.iter()
                .find(|r| r.id == RecipeId::LatexmkPdf)
                .unwrap()
                .command_preview,
            "latexmk -pdf -synctex=1 -interaction=nonstopmode -file-line-error -outdir=.build -no-shell-escape main.tex"
        );
        assert_eq!(
            choose(RecipeId::LatexmkPdf, None, &tex),
            (RecipeId::DirectPdf, false)
        );
        assert_eq!(
            choose(
                RecipeId::LatexmkPdf,
                Some(texmeta::TexProgram::Xelatex),
                &tex
            ),
            (RecipeId::DirectXe, true)
        );
        assert_eq!(
            choose(
                RecipeId::DirectPdf,
                Some(texmeta::TexProgram::Lualatex),
                &texlive(true)
            ),
            (RecipeId::LatexmkLua, true)
        );
        let mut only_t = TexDistribution::none();
        only_t.tools.insert(TexTool::Tectonic, "/t".into());
        assert_eq!(
            choose(RecipeId::LatexmkPdf, None, &only_t),
            (RecipeId::Tectonic, false)
        );
        // Rien : la recette demandée est renvoyée (l'appel échouera en `unavailable`).
        assert_eq!(
            choose(RecipeId::LatexmkPdf, None, &TexDistribution::none()).0,
            RecipeId::LatexmkPdf
        );
    }
}
