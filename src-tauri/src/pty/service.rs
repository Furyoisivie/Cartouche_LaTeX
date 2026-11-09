// SPDX-License-Identifier: GPL-3.0-or-later
//! Sessions `portable-pty` (TRM-01, TRM-02, TRM-09, TRM-11) : lecture
//! bloquante dans un thread dédié, coalescence 8 ms ou 64 Kio, tampon
//! circulaire de 256 Kio pour `pty_attach`, envoi binaire (repli texte).

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};

use crate::ipc::error::{ErrorCode, IpcError};
use crate::ipc::events::{self, Emitter};
use crate::ipc::types::*;

pub const COALESCE: Duration = Duration::from_millis(8);
pub const COALESCE_BYTES: usize = 64 * 1024;
pub const BACKLOG: usize = 256 * 1024;

/// Destination de la sortie d'une session (canal Tauri en production).
pub trait PtyOutput: Send + Sync {
    /// Renvoie `false` si la destination est fermée (webview rechargé).
    fn send(&self, data: &[u8]) -> bool;
}

/// Décodeur UTF-8 incrémental (repli texte de TRM-02) : garde les octets incomplets.
#[derive(Default)]
pub struct Utf8Carry {
    rest: Vec<u8>,
}

impl Utf8Carry {
    pub fn push(&mut self, bytes: &[u8]) -> String {
        let mut data = std::mem::take(&mut self.rest);
        data.extend_from_slice(bytes);
        let mut out = String::new();
        let mut slice = &data[..];
        loop {
            match std::str::from_utf8(slice) {
                Ok(s) => {
                    out.push_str(s);
                    break;
                }
                Err(e) => {
                    let (ok, bad) = slice.split_at(e.valid_up_to());
                    out.push_str(std::str::from_utf8(ok).unwrap_or(""));
                    match e.error_len() {
                        None => {
                            self.rest = bad.to_vec();
                            break;
                        }
                        Some(n) => {
                            out.push('\u{FFFD}');
                            slice = &bad[n..];
                        }
                    }
                }
            }
        }
        out
    }
}

struct Session {
    info: PtySession,
    /// `None` une fois le processus terminé : sous Windows, libérer le pseudo-console
    /// (`ClosePseudoConsole`) est ce qui ferme le tube de sortie et débloque le lecteur.
    master: Mutex<Option<Box<dyn MasterPty + Send>>>,
    writer: Mutex<Box<dyn Write + Send>>,
    killer: Mutex<Box<dyn portable_pty::ChildKiller + Send + Sync>>,
    output: Mutex<Option<Arc<dyn PtyOutput>>>,
    backlog: Mutex<VecDeque<u8>>,
    alive: std::sync::atomic::AtomicBool,
}

/// Paramètres d'un lancement (déjà résolus).
#[derive(Debug, Clone)]
pub struct SpawnParams {
    pub profile_id: String,
    pub title: String,
    pub exe: PathBuf,
    pub args: Vec<String>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    pub cols: u16,
    pub rows: u16,
}

pub struct PtyService {
    emitter: Emitter,
    sessions: Mutex<HashMap<String, Arc<Session>>>,
    counter: Mutex<u32>,
    pub cache: super::profiles::ProfileCache,
}

impl PtyService {
    pub fn new(emitter: Emitter) -> Arc<Self> {
        Arc::new(Self {
            emitter,
            sessions: Mutex::new(HashMap::new()),
            counter: Mutex::new(0),
            cache: Default::default(),
        })
    }

    pub fn count(&self) -> u32 {
        self.sessions
            .lock()
            .values()
            .filter(|s| s.alive.load(std::sync::atomic::Ordering::SeqCst))
            .count() as u32
    }

    pub fn spawn(
        self: &Arc<Self>,
        p: SpawnParams,
        output: Arc<dyn PtyOutput>,
    ) -> Result<PtySession, IpcError> {
        if p.cols == 0 || p.rows == 0 {
            return Err(IpcError::invalid("Taille de terminal invalide."));
        }
        let sys = native_pty_system();
        let pair = sys
            .openpty(PtySize {
                rows: p.rows,
                cols: p.cols,
                pixel_width: 0,
                pixel_height: 0,
            })
            .map_err(|e| {
                IpcError::new(
                    ErrorCode::SpawnFailed,
                    format!("Création du terminal impossible : {e}"),
                )
            })?;
        // `.cmd`/`.bat` (npm : claude.cmd, codex.cmd) : `cmd.exe /d /s /c` avec la ligne échappée
        // transmise par variable (TRM-04, I-4 de la revue ; voir `proc::spawn::cmd_via_env`).
        let mut cmd = if cfg!(windows) && crate::proc::resolve::needs_cmd(&p.exe) {
            let args: Vec<std::ffi::OsString> = p.args.iter().map(Into::into).collect();
            let (argv, (k, v)) = crate::proc::spawn::cmd_via_env(&p.exe, &args);
            let mut c = CommandBuilder::new(
                std::env::var_os("ComSpec").unwrap_or_else(|| "cmd.exe".into()),
            );
            c.args(argv);
            c.env(k, v);
            c
        } else {
            let mut c = CommandBuilder::new(&p.exe);
            c.args(&p.args);
            c
        };
        cmd.cwd(&p.cwd);
        cmd.env("TERM", "xterm-256color");
        cmd.env("COLORTERM", "truecolor");
        for (k, v) in &p.env {
            cmd.env(k, v);
        }
        let child = pair.slave.spawn_command(cmd).map_err(|e| {
            IpcError::new(
                ErrorCode::SpawnFailed,
                format!("Lancement de {} impossible : {e}", p.exe.display()),
            )
        })?;
        drop(pair.slave);
        let pid = child.process_id().unwrap_or(0);
        let killer = child.clone_killer();
        let reader = pair
            .master
            .try_clone_reader()
            .map_err(|e| IpcError::new(ErrorCode::SpawnFailed, e.to_string()))?;
        let writer = pair
            .master
            .take_writer()
            .map_err(|e| IpcError::new(ErrorCode::SpawnFailed, e.to_string()))?;
        #[cfg(windows)]
        attach_to_job(pid);
        let n = {
            let mut c = self.counter.lock();
            *c += 1;
            *c
        };
        let id = format!("pty-{n}-{}", &uuid::Uuid::new_v4().to_string()[..8]);
        let info = PtySession {
            session_id: id.clone(),
            profile_id: p.profile_id.clone(),
            title: p.title.clone(),
            pid,
            cwd: crate::files::paths::display_abs(&p.cwd),
            exe: crate::files::paths::display_abs(&p.exe),
            started_at_ms: now_ms(),
        };
        let s = Arc::new(Session {
            info: info.clone(),
            master: Mutex::new(Some(pair.master)),
            writer: Mutex::new(writer),
            killer: Mutex::new(killer),
            output: Mutex::new(Some(output)),
            backlog: Mutex::new(VecDeque::with_capacity(BACKLOG)),
            alive: std::sync::atomic::AtomicBool::new(true),
        });
        self.sessions.lock().insert(id.clone(), s.clone());
        self.start_reader(s, reader, child);
        Ok(info)
    }

    fn start_reader(
        self: &Arc<Self>,
        s: Arc<Session>,
        mut reader: Box<dyn Read + Send>,
        mut child: Box<dyn portable_pty::Child + Send + Sync>,
    ) {
        let (tx, rx) = std::sync::mpsc::channel::<Vec<u8>>();
        // Lecture bloquante.
        std::thread::Builder::new()
            .name(format!("pty-read-{}", s.info.session_id))
            .spawn(move || {
                let mut buf = vec![0u8; 32 * 1024];
                loop {
                    match reader.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            if tx.send(buf[..n].to_vec()).is_err() {
                                break;
                            }
                        }
                    }
                }
            })
            .ok();
        // Attente du processus. Sous ConPTY, la fin de l'enfant ne ferme pas le tube de sortie :
        // seul `ClosePseudoConsole` (libération du master) le fait. Sans cela le lecteur ne voit
        // jamais la fin de fichier et `pty:exit` n'est jamais émis (onglet figé après `exit`).
        let (exit_tx, exit_rx) = std::sync::mpsc::channel::<Option<i32>>();
        let waited = s.clone();
        std::thread::Builder::new()
            .name(format!("pty-wait-{}", s.info.session_id))
            .spawn(move || {
                let code = child.wait().ok().map(|st| st.exit_code() as i32);
                if cfg!(windows) {
                    drop(waited.master.lock().take());
                }
                let _ = exit_tx.send(code);
            })
            .ok();
        // Coalescence et envoi ; fin de session.
        let me = Arc::downgrade(self);
        std::thread::Builder::new()
            .name(format!("pty-out-{}", s.info.session_id))
            .spawn(move || {
                let mut pending: Vec<u8> = Vec::with_capacity(COALESCE_BYTES);
                let mut first_at: Option<Instant> = None;
                let flush = |pending: &mut Vec<u8>, s: &Session| {
                    if pending.is_empty() {
                        return;
                    }
                    {
                        let mut b = s.backlog.lock();
                        b.extend(pending.iter().copied());
                        let over = b.len().saturating_sub(BACKLOG);
                        if over > 0 {
                            b.drain(..over);
                        }
                    }
                    let out = s.output.lock().clone();
                    if let Some(o) = out
                        && !o.send(pending)
                    {
                        // Canal fermé : la session reste vivante, rattachable par `pty_attach`.
                        *s.output.lock() = None;
                    }
                    pending.clear();
                };
                loop {
                    let timeout = match first_at {
                        Some(t) => COALESCE.saturating_sub(t.elapsed()),
                        None => Duration::from_secs(3600),
                    };
                    match rx.recv_timeout(timeout) {
                        Ok(chunk) => {
                            if first_at.is_none() {
                                first_at = Some(Instant::now());
                            }
                            pending.extend_from_slice(&chunk);
                            if pending.len() >= COALESCE_BYTES {
                                flush(&mut pending, &s);
                                first_at = None;
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            flush(&mut pending, &s);
                            first_at = None;
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            flush(&mut pending, &s);
                            break;
                        }
                    }
                }
                let code = exit_rx.recv().ok().flatten();
                s.alive.store(false, std::sync::atomic::Ordering::SeqCst);
                if let Some(svc) = me.upgrade() {
                    svc.sessions.lock().remove(&s.info.session_id);
                    svc.emitter.emit(
                        events::PTY_EXIT,
                        &PtyExitEvent {
                            session_id: s.info.session_id.clone(),
                            exit_code: code,
                        },
                    );
                }
            })
            .ok();
    }

    fn get(&self, id: &str) -> Result<Arc<Session>, IpcError> {
        self.sessions
            .lock()
            .get(id)
            .cloned()
            .ok_or_else(|| IpcError::not_found("Session de terminal"))
    }

    pub fn write(&self, id: &str, data: &str) -> Result<(), IpcError> {
        let s = self.get(id)?;
        let mut w = s.writer.lock();
        w.write_all(data.as_bytes())
            .and_then(|_| w.flush())
            .map_err(|e| IpcError::io(&e, "Écriture dans le terminal impossible"))
    }

    pub fn resize(&self, id: &str, cols: u16, rows: u16) -> Result<(), IpcError> {
        if cols == 0 || rows == 0 || cols > 2000 || rows > 1000 {
            return Err(IpcError::invalid("Taille de terminal invalide."));
        }
        let s = self.get(id)?;
        let master = s.master.lock();
        // Processus déjà terminé : la session est en cours de fermeture, rien à redimensionner.
        let Some(m) = master.as_ref() else {
            return Ok(());
        };
        m.resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        })
        .map_err(|e| IpcError::internal(format!("Redimensionnement du terminal impossible : {e}")))
    }

    pub fn kill(&self, id: &str) -> Result<(), IpcError> {
        let s = self.get(id)?;
        kill_tree(s.info.pid);
        let _ = s.killer.lock().kill();
        Ok(())
    }

    pub fn kill_all(&self) {
        let all: Vec<Arc<Session>> = self.sessions.lock().values().cloned().collect();
        for s in all {
            kill_tree(s.info.pid);
            let _ = s.killer.lock().kill();
        }
    }

    pub fn list(&self) -> Vec<PtySession> {
        let mut v: Vec<PtySession> = self
            .sessions
            .lock()
            .values()
            .filter(|s| s.alive.load(std::sync::atomic::Ordering::SeqCst))
            .map(|s| s.info.clone())
            .collect();
        v.sort_by_key(|s| s.started_at_ms);
        v
    }

    /// Remplace la destination et renvoie le tampon circulaire (texte UTF-8).
    pub fn attach(
        &self,
        id: &str,
        output: Arc<dyn PtyOutput>,
    ) -> Result<PtyAttachResult, IpcError> {
        let s = self.get(id)?;
        let backlog: Vec<u8> = s.backlog.lock().iter().copied().collect();
        let (text, tail) = split_backlog(&backlog);
        {
            // Les octets d'un caractère coupé en fin de tampon partent en tête du canal, avant toute
            // sortie nouvelle (même verrou que l'envoi) : le décodeur UTF-8 de xterm les recolle.
            let mut out = s.output.lock();
            if !tail.is_empty() {
                output.send(tail);
            }
            *out = Some(output);
        }
        Ok(PtyAttachResult {
            session: s.info.clone(),
            backlog: text,
        })
    }

    pub fn foreground(&self, id: &str) -> Result<PtyForeground, IpcError> {
        let s = self.get(id)?;
        Ok(super::foreground::detect(s.info.pid))
    }
}

/// Termine l'arbre de processus d'une session.
fn kill_tree(pid: u32) {
    if pid == 0 {
        return;
    }
    #[cfg(windows)]
    {
        // Le Job Object de la session est fermé ; repli : taskkill /T.
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .creation_flags_no_window()
            .status();
    }
    #[cfg(unix)]
    {
        for child in super::foreground::descendants(pid) {
            unsafe {
                libc_kill(child as i32, 9);
            }
        }
    }
}

#[cfg(unix)]
unsafe fn libc_kill(pid: i32, sig: i32) {
    unsafe extern "C" {
        fn kill(pid: i32, sig: i32) -> i32;
    }
    unsafe {
        kill(pid, sig);
    }
}

#[cfg(windows)]
trait NoWindow {
    fn creation_flags_no_window(&mut self) -> &mut Self;
}
#[cfg(windows)]
impl NoWindow for std::process::Command {
    fn creation_flags_no_window(&mut self) -> &mut Self {
        use std::os::windows::process::CommandExt;
        self.creation_flags(0x0800_0000)
    }
}

/// Rattache le processus ConPTY à un Job Object fermé avec l'application (3.1 règle 4).
#[cfg(windows)]
fn attach_to_job(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::JobObjects::*;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SET_QUOTA, PROCESS_TERMINATE};
    static JOB: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let job = *JOB.get_or_init(|| unsafe {
        match CreateJobObjectW(None, windows::core::PCWSTR::null()) {
            Ok(h) => {
                let mut info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                let _ = SetInformationJobObject(
                    h,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
                );
                h.0 as usize
            }
            Err(_) => 0,
        }
    });
    if job == 0 || pid == 0 {
        return;
    }
    unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SET_QUOTA | PROCESS_TERMINATE, false, pid) {
            let _ = AssignProcessToJobObject(windows::Win32::Foundation::HANDLE(job as *mut _), p);
            let _ = CloseHandle(p);
        }
    }
}

/// Découpe le tampon de rattachement (TRM-09) : texte UTF-8 complet, et octets d'un caractère commencé
/// mais incomplet à la fin. Le début peut aussi couper un caractère (tampon circulaire) : les octets de
/// continuation initiaux sont sautés.
pub fn split_backlog(backlog: &[u8]) -> (String, &[u8]) {
    let start = backlog
        .iter()
        .position(|b| (b & 0xC0) != 0x80)
        .unwrap_or(backlog.len());
    let body = &backlog[start..];
    let cut = match std::str::from_utf8(body) {
        Ok(_) => body.len(),
        Err(e) if e.error_len().is_none() => e.valid_up_to(),
        Err(_) => {
            // Octets invalides au milieu : on cherche seulement une séquence incomplète finale.
            let mut i = body.len();
            let mut k = 0;
            while i > 0 && k < 4 && (body[i - 1] & 0xC0) == 0x80 {
                i -= 1;
                k += 1;
            }
            if i > 0 && body[i - 1] >= 0xC0 {
                let need = match body[i - 1] {
                    0xC0..=0xDF => 2,
                    0xE0..=0xEF => 3,
                    _ => 4,
                };
                if body.len() - (i - 1) < need {
                    i - 1
                } else {
                    body.len()
                }
            } else {
                body.len()
            }
        }
    };
    (
        String::from_utf8_lossy(&body[..cut]).into_owned(),
        &body[cut..],
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backlog_split_keeps_partial_character_for_the_channel() {
        // "À\u{a0}€" coupé au milieu de "€" (E2 82 | AC) et commençant au milieu de "é" (C3 | A9).
        let mut b = "é".as_bytes()[1..].to_vec();
        b.extend_from_slice("ok À\u{a0}".as_bytes());
        b.extend_from_slice(&"€".as_bytes()[..2]);
        let (text, tail) = split_backlog(&b);
        assert_eq!(text, "ok À\u{a0}");
        assert_eq!(tail, &"€".as_bytes()[..2]);
        // Le reste arrive par le canal : tail + suite = caractère complet.
        let mut c = Utf8Carry::default();
        assert_eq!(c.push(tail), "");
        assert_eq!(c.push(&"€".as_bytes()[2..]), "€");
        let (t2, tail2) = split_backlog("abc".as_bytes());
        assert_eq!((t2.as_str(), tail2.len()), ("abc", 0));
        let (t3, tail3) = split_backlog(b"a\xFFb\xC3");
        assert_eq!((t3.as_str(), tail3), ("a\u{FFFD}b", &b"\xC3"[..]));
    }

    #[test]
    fn utf8_carry_nbsp_split_across_two_chunks() {
        // Espace insécable U+00A0 = C2 A0 : décodé en Latin-1 il donnerait "Â " (bogue c).
        let mut c = Utf8Carry::default();
        let s = "{À\u{a0}\\qty".as_bytes();
        let cut = s.iter().position(|&b| b == 0xC2).unwrap() + 1;
        let out = c.push(&s[..cut]) + &c.push(&s[cut..]);
        assert_eq!(out, "{À\u{a0}\\qty");
        assert!(!out.contains('Â'));
    }

    #[test]
    fn utf8_carry() {
        let mut c = Utf8Carry::default();
        let e = "é€".as_bytes();
        assert_eq!(c.push(&e[..1]), "");
        assert_eq!(c.push(&e[1..3]), "é");
        assert_eq!(c.push(&e[3..]), "€");
        assert_eq!(c.push(b"a\xFFb"), "a\u{FFFD}b");
    }

    // Utilisé seulement par les tests Unix ci-dessous : sans ce cfg, `dead_code` sous Windows.
    #[cfg(unix)]
    struct Collect(Mutex<Vec<u8>>, Mutex<u32>);
    #[cfg(unix)]
    impl PtyOutput for Collect {
        fn send(&self, d: &[u8]) -> bool {
            self.0.lock().extend_from_slice(d);
            *self.1.lock() += 1;
            true
        }
    }

    #[cfg(unix)]
    fn params(script: &str) -> SpawnParams {
        SpawnParams {
            profile_id: "cmd".into(),
            title: "test".into(),
            exe: "/bin/sh".into(),
            args: vec!["-c".into(), script.into()],
            cwd: std::env::temp_dir(),
            env: [("CARTOUCHE_PROJECT".to_string(), "/p".to_string())]
                .into_iter()
                .collect(),
            cols: 80,
            rows: 24,
        }
    }

    #[cfg(unix)]
    fn wait_until(f: impl Fn() -> bool) -> bool {
        for _ in 0..500 {
            if f() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        false
    }

    #[cfg(unix)]
    #[test]
    fn echo_utf8_env_and_exit() {
        let rec = crate::ipc::events::RecordingSink::new();
        let svc = PtyService::new(Emitter(rec.clone()));
        let out = Arc::new(Collect(Mutex::new(vec![]), Mutex::new(0)));
        let s = svc
            .spawn(
                params(
                    "printf 'é€ %s %s' \"$TERM\" \"$CARTOUCHE_PROJECT\"; read x; echo \"lu=$x\"",
                ),
                out.clone(),
            )
            .unwrap();
        assert!(s.pid > 0);
        assert!(wait_until(
            || String::from_utf8_lossy(&out.0.lock()).contains("é€ xterm-256color /p")
        ));
        svc.write(&s.session_id, "bonjour\r").unwrap();
        assert!(wait_until(
            || String::from_utf8_lossy(&out.0.lock()).contains("lu=bonjour")
        ));
        assert!(wait_until(|| !rec.of(events::PTY_EXIT).is_empty()));
        assert_eq!(rec.of(events::PTY_EXIT)[0]["exitCode"], 0);
        assert_eq!(
            svc.write(&s.session_id, "x").unwrap_err().code,
            ErrorCode::NotFound
        );
    }

    #[cfg(unix)]
    #[test]
    fn attach_resize_kill_and_throughput() {
        let rec = crate::ipc::events::RecordingSink::new();
        let svc = PtyService::new(Emitter(rec.clone()));
        let out = Arc::new(Collect(Mutex::new(vec![]), Mutex::new(0)));
        // 10 Mio de sortie, puis attente.
        let s = svc
            .spawn(
                params("head -c 10485760 /dev/zero | tr '\\0' 'a'; echo FIN; sleep 30"),
                out.clone(),
            )
            .unwrap();
        let t = Instant::now();
        assert!(
            wait_until(|| out.0.lock().ends_with(b"FIN\r\n")),
            "sortie incomplète : {} octets",
            out.0.lock().len()
        );
        let el = t.elapsed();
        assert!(el < Duration::from_secs(3), "10 Mio en {el:?}");
        let sends = *out.1.lock();
        assert!(
            sends < 2000,
            "{sends} envois : la coalescence ne fonctionne pas"
        );
        svc.resize(&s.session_id, 120, 40).unwrap();
        assert_eq!(
            svc.resize(&s.session_id, 0, 40).unwrap_err().code,
            ErrorCode::InvalidArgument
        );
        let out2 = Arc::new(Collect(Mutex::new(vec![]), Mutex::new(0)));
        let a = svc.attach(&s.session_id, out2).unwrap();
        assert!(a.backlog.len() <= BACKLOG && a.backlog.ends_with("FIN\r\n"));
        assert_eq!(svc.list().len(), 1);
        let fg = svc.foreground(&s.session_id).unwrap();
        assert!(fg.running, "sleep est un processus enfant actif");
        svc.kill(&s.session_id).unwrap();
        assert!(wait_until(|| !rec.of(events::PTY_EXIT).is_empty()));
        assert!(svc.list().is_empty());
    }
}
