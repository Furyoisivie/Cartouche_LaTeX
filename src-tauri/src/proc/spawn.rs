// SPDX-License-Identifier: GPL-3.0-or-later
//! Lancement des processus enfants de compilation (3.1 règle 4, WIN-08) :
//! Job Object avec `KILL_ON_JOB_CLOSE` sous Windows, groupe de processus sous
//! Unix, `CREATE_NO_WINDOW`, sans shell ; `.bat`/`.cmd` via `cmd.exe /d /s /c`
//! avec échappement correct.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use process_wrap::tokio::*;

use super::resolve::needs_cmd;

/// Description d'un lancement.
#[derive(Debug, Clone, Default)]
pub struct SpawnSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub cwd: PathBuf,
    pub env: Vec<(OsString, OsString)>,
    pub env_remove: Vec<OsString>,
    /// Entrée standard fermée (`Stdio::null`) ; toujours vrai pour les moteurs (CMP-11).
    pub stdin_null: bool,
}

/// Échappement d'un argument selon les règles de `CommandLineToArgvW`.
pub fn quote_windows_arg(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '\n', '\x0b', '"']) {
        return arg.to_string();
    }
    let mut out = String::from("\"");
    let mut backslashes = 0usize;
    for c in arg.chars() {
        match c {
            '\\' => backslashes += 1,
            '"' => {
                out.extend(std::iter::repeat_n('\\', backslashes * 2 + 1));
                out.push('"');
                backslashes = 0;
            }
            _ => {
                out.extend(std::iter::repeat_n('\\', backslashes));
                out.push(c);
                backslashes = 0;
            }
        }
    }
    out.extend(std::iter::repeat_n('\\', backslashes * 2));
    out.push('"');
    out
}

/// Échappement pour `cmd.exe` : chaque métacaractère est préfixé par `^`
/// après l'échappement `CommandLineToArgvW` (règles de `cmd /s /c`).
pub fn quote_cmd_arg(arg: &str) -> String {
    let q = quote_windows_arg(arg);
    let mut out = String::with_capacity(q.len() + 8);
    for c in q.chars() {
        if matches!(c, '(' | ')' | '%' | '!' | '^' | '"' | '<' | '>' | '&' | '|') {
            out.push('^');
        }
        out.push(c);
    }
    out
}

/// Ligne de commande complète pour `cmd.exe /d /s /c "<...>"`.
pub fn cmd_line_for_batch(script: &Path, args: &[OsString]) -> String {
    let mut inner = quote_cmd_arg(&script.to_string_lossy());
    for a in args {
        inner.push(' ');
        inner.push_str(&quote_cmd_arg(&a.to_string_lossy()));
    }
    format!("/d /s /c \"{inner}\"")
}

/// Variable d'environnement qui porte la ligne d'un `.cmd`/`.bat` lancé dans un terminal.
pub const CMD_LINE_VAR: &str = "CARTOUCHE_CMD_LINE";

/// Lancement d'un `.cmd`/`.bat` par une API qui impose l'échappement `CommandLineToArgvW` de chaque
/// argument (portable-pty, sans équivalent de `raw_arg`) : on ne peut pas y produire la forme
/// `/s /c "<ligne>"`, et sans `/s` cmd retire les mauvais guillemets dès que le chemin contient une
/// espace (« C:\Users\Jean Dupont\...\claude.cmd », I-4 de la revue). La ligne, échappée comme pour
/// la compilation (`quote_cmd_arg`), passe donc par une variable que cmd développe lui-même :
/// `cmd.exe /d /s /c %CARTOUCHE_CMD_LINE%`. Le développement des `%` a lieu une seule fois, avant
/// l'analyse des métacaractères : la ligne est analysée exactement comme `"<ligne>"` après `/s`.
/// Renvoie les arguments de `cmd.exe` et la variable à définir.
pub fn cmd_via_env(script: &Path, args: &[OsString]) -> (Vec<OsString>, (String, String)) {
    let mut inner = quote_cmd_arg(&script.to_string_lossy());
    for a in args {
        inner.push(' ');
        inner.push_str(&quote_cmd_arg(&a.to_string_lossy()));
    }
    (
        ["/d", "/s", "/c"]
            .into_iter()
            .map(OsString::from)
            .chain(std::iter::once(OsString::from(format!("%{CMD_LINE_VAR}%"))))
            .collect(),
        (CMD_LINE_VAR.to_string(), inner),
    )
}

/// Aperçu lisible d'une commande (affiché dans l'UI et les journaux).
pub fn preview(program: &Path, args: &[OsString]) -> String {
    let mut s = quote_windows_arg(&program.to_string_lossy());
    for a in args {
        s.push(' ');
        s.push_str(&quote_windows_arg(&a.to_string_lossy()));
    }
    s
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Construit la commande enveloppée (Job Object ou groupe de processus).
pub fn build_command(spec: &SpawnSpec) -> CommandWrap {
    let (program, args): (PathBuf, Vec<OsString>) = if cfg!(windows) && needs_cmd(&spec.program) {
        let comspec = std::env::var_os("ComSpec")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("C:\\Windows\\System32\\cmd.exe"));
        (comspec, vec![])
    } else {
        (spec.program.clone(), spec.args.clone())
    };
    let batch_line = if cfg!(windows) && needs_cmd(&spec.program) {
        Some(cmd_line_for_batch(&spec.program, &spec.args))
    } else {
        None
    };
    let mut cmd = CommandWrap::with_new(&program, |c| {
        c.args(&args);
        c.current_dir(&spec.cwd);
        for k in &spec.env_remove {
            c.env_remove(k);
        }
        for (k, v) in &spec.env {
            c.env(k, v);
        }
        c.stdout(std::process::Stdio::piped());
        c.stderr(std::process::Stdio::piped());
        if spec.stdin_null {
            c.stdin(std::process::Stdio::null());
        }
        c.kill_on_drop(true);
        #[cfg(windows)]
        if let Some(line) = &batch_line {
            c.raw_arg(line);
        }
        let _ = &batch_line;
    });
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::PROCESS_CREATION_FLAGS;
        cmd.wrap(CreationFlags(PROCESS_CREATION_FLAGS(CREATE_NO_WINDOW)));
        cmd.wrap(JobObject);
    }
    #[cfg(unix)]
    {
        cmd.wrap(ProcessGroup::leader());
    }
    cmd.wrap(KillOnDrop);
    cmd
}

/// Lance le processus. L'enfant enveloppé tue tout l'arbre (`TerminateJobObject` / `killpg`).
pub fn spawn(spec: &SpawnSpec) -> std::io::Result<Box<dyn ChildWrapper>> {
    build_command(spec).spawn()
}

/// Environnement des moteurs TeX (CMP-02) : largeur des lignes de journal,
/// `TEXMFOUTPUT` retiré, `binDir` en tête du PATH.
pub fn tex_env(bin_dir: Option<&Path>) -> (Vec<(OsString, OsString)>, Vec<OsString>) {
    let mut env: Vec<(OsString, OsString)> = vec![
        ("max_print_line".into(), "1000".into()),
        ("error_line".into(), "254".into()),
        ("half_error_line".into(), "238".into()),
    ];
    if let Some(b) = bin_dir {
        let cur = std::env::var_os("PATH").unwrap_or_default();
        let mut parts: Vec<PathBuf> = vec![b.to_path_buf()];
        parts.extend(std::env::split_paths(&cur));
        if let Ok(joined) = std::env::join_paths(parts) {
            env.push(("PATH".into(), joined));
        }
    }
    (env, vec!["TEXMFOUTPUT".into()])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_quoting() {
        assert_eq!(quote_windows_arg("main.tex"), "main.tex");
        assert_eq!(
            quote_windows_arg("Mémoire 2026\\main.tex"),
            "\"Mémoire 2026\\main.tex\""
        );
        assert_eq!(quote_windows_arg("a\"b"), "\"a\\\"b\"");
        assert_eq!(
            quote_windows_arg("C:\\dir with space\\"),
            "\"C:\\dir with space\\\\\""
        );
        assert_eq!(quote_windows_arg(""), "\"\"");
    }

    #[test]
    fn cmd_quoting() {
        assert_eq!(quote_cmd_arg("a&b"), "a^&b");
        assert_eq!(quote_cmd_arg("100%"), "100^%");
        assert_eq!(quote_cmd_arg("x y"), "^\"x y^\"");
        let line = cmd_line_for_batch(
            Path::new("C:\\Users\\Iker\\AppData\\Roaming\\npm\\claude.cmd"),
            &["--model".into(), "a b".into()],
        );
        assert_eq!(
            line,
            "/d /s /c \"C:\\Users\\Iker\\AppData\\Roaming\\npm\\claude.cmd --model ^\"a b^\"\""
        );
    }

    /// I-4 : `.cmd` dans un dossier avec espace, argument avec espace et métacaractères.
    #[test]
    fn cmd_via_env_line() {
        let (argv, (k, v)) = cmd_via_env(
            Path::new("C:\\Users\\Jean Dupont\\AppData\\Roaming\\npm\\claude.cmd"),
            &["--model".into(), "a b".into(), "x&y".into()],
        );
        assert_eq!(
            argv,
            ["/d", "/s", "/c", "%CARTOUCHE_CMD_LINE%"].map(OsString::from)
        );
        assert_eq!(k, CMD_LINE_VAR);
        assert_eq!(
            v,
            "^\"C:\\Users\\Jean Dupont\\AppData\\Roaming\\npm\\claude.cmd^\" --model ^\"a b^\" x^&y"
        );
        // Aucun argument de cmd.exe ne contient d'espace ni de guillemet : portable-pty les passe
        // tels quels, sans échappement.
        assert!(
            argv.iter()
                .all(|a| !a.to_string_lossy().contains([' ', '"']))
        );
        // Même échappement que la compilation (`cmd_line_for_batch`), sans les guillemets externes.
        let line = cmd_line_for_batch(
            Path::new("C:\\Users\\Jean Dupont\\AppData\\Roaming\\npm\\claude.cmd"),
            &["--model".into(), "a b".into(), "x&y".into()],
        );
        assert_eq!(line, format!("/d /s /c \"{v}\""));
    }

    #[test]
    fn env_for_engines() {
        let (env, rm) = tex_env(Some(Path::new("/opt/texlive/bin")));
        assert!(
            env.iter()
                .any(|(k, v)| k == "max_print_line" && v == "1000")
        );
        let path = env.iter().find(|(k, _)| k == "PATH").unwrap().1.clone();
        assert!(
            std::env::split_paths(&path)
                .next()
                .unwrap()
                .ends_with("bin")
        );
        assert_eq!(rm, vec![OsString::from("TEXMFOUTPUT")]);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn spawn_and_kill_tree() {
        let spec = SpawnSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), "sleep 30 & sleep 30; echo fin".into()],
            cwd: std::env::temp_dir(),
            stdin_null: true,
            ..Default::default()
        };
        let mut child = spawn(&spec).unwrap();
        let pid = child.id().unwrap();
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let t = std::time::Instant::now();
        Box::into_pin(child.kill()).await.unwrap();
        assert!(t.elapsed() < std::time::Duration::from_millis(500));
        // Le groupe entier a disparu.
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        let alive = std::process::Command::new("sh")
            .arg("-c")
            .arg(format!("ps -o stat= -g {pid} | grep -v '^Z' | wc -l"))
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&alive.stdout).trim(), "0");
    }
}
