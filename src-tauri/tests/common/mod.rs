// SPDX-License-Identifier: GPL-3.0-or-later
//! Outils communs des tests d'intégration : `Core` sans webview, copie de fixtures.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use cartouche_lib::ipc::events::RecordingSink;
use cartouche_lib::ipc::types::*;
use cartouche_lib::settings::AppDirs;
use cartouche_lib::state::{Core, CoreOptions};

pub fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/projects")
        .join(name)
}

pub fn copy_dir(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst).unwrap();
    for e in std::fs::read_dir(src).unwrap() {
        let e = e.unwrap();
        let t = dst.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), &t).unwrap();
        }
    }
}

pub struct Env {
    pub tmp: tempfile::TempDir,
    pub core: Arc<Core>,
    pub rec: Arc<RecordingSink>,
}

impl Env {
    pub fn project_dir(&self, name: &str) -> PathBuf {
        self.tmp.path().join("projets").join(name)
    }
}

pub fn hardware() -> HardwareInfo {
    HardwareInfo {
        ram_bytes: 16 << 30,
        cpu_logical: 8,
        gpus: vec![],
        on_battery: false,
        power_saver: false,
        recommended_preset: PerformancePreset::Portable,
    }
}

/// Crée un `Core` avec une configuration isolée et copie la fixture `project`.
pub fn env_with(project: &str) -> Env {
    let tmp = tempfile::tempdir().unwrap();
    let dirs = AppDirs::under(tmp.path().join("cfg"));
    let rec = RecordingSink::new();
    let mut opts = CoreOptions::new(dirs, rec.clone());
    opts.hardware = Some(hardware());
    // Jamais le trousseau de l'OS dans les tests.
    opts.secrets = Arc::new(cartouche_lib::secrets::MemoryStore::default());
    let core = Core::new(tokio::runtime::Handle::current(), opts);
    let dst = tmp.path().join("projets").join(project);
    copy_dir(&fixture(project), &dst);
    Env { tmp, core, rec }
}

pub async fn wait_for(mut f: impl FnMut() -> bool, ms: u64) -> bool {
    let t = std::time::Instant::now();
    while t.elapsed() < Duration::from_millis(ms) {
        if f() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    f()
}

/// Fausse distribution TeX (scripts shell) pour les tests Unix : `pdflatex`
/// écrit un log, un PDF et un SyncTeX ; `latexmk` délègue à `pdflatex`.
#[cfg(unix)]
pub fn fake_texlive(dir: &Path, log_body: &str, exit_code: i32) -> TexDistribution {
    use std::os::unix::fs::PermissionsExt;
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("fake.log"), log_body).unwrap();
    let pdflatex = format!(
        r#"#!/bin/sh
# Faux pdflatex : -output-directory=<d> ... <racine>
out="."
for a in "$@"; do
  case "$a" in
    -output-directory=*) out="${{a#-output-directory=}}";;
    -*) ;;
    *) root="$a";;
  esac
done
stem=$(basename "$root" .tex)
mkdir -p "$out"
echo "This is pdfTeX, Version 3.141592653-2.6-1.40.28 (TeX Live 2026)"
echo "max_print_line=$max_print_line"
cp "{log}" "$out/$stem.log"
printf '%%PDF-1.7 fake\n' > "$out/$stem.pdf"
cat > "$out/$stem.synctex" <<EOS
SyncTeX Version:1
Input:1:$(pwd)/$root
Output:pdf
Magnification:1000
Unit:1
X Offset:0
Y Offset:0
Content:
{{1
[1,1:4736286,47362867:22609920,42626580,0
(1,3:4736286,6578176:15826943,454819,127139
)
(1,4:4736286,7367603:15826943,454819,127139
)
]
}}1
Postamble:
EOS
exit {code}
"#,
        log = dir.join("fake.log").display(),
        code = exit_code
    );
    let latexmk = format!(
        r#"#!/bin/sh
echo "Latexmk: This is Latexmk, John Collins, 7 Apr. 2025. Version 4.87."
out="."
args=""
for a in "$@"; do
  case "$a" in
    -outdir=*) out="${{a#-outdir=}}";;
    -c) echo "Latexmk: cleaning"; exit 0;;
    -*) ;;
    *) root="$a";;
  esac
done
echo "Run number 1 of rule 'pdflatex'"
exec "{dir}/pdflatex" -output-directory="$out" "$root"
"#,
        dir = dir.display()
    );
    for (name, body) in [
        ("pdflatex", pdflatex.as_str()),
        ("latexmk", latexmk.as_str()),
    ] {
        let p = dir.join(name);
        std::fs::write(&p, body).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let mut tools = std::collections::BTreeMap::new();
    tools.insert(
        TexTool::Pdflatex,
        dir.join("pdflatex").display().to_string(),
    );
    tools.insert(TexTool::Latexmk, dir.join("latexmk").display().to_string());
    TexDistribution {
        kind: TexDistributionKind::Texlive,
        year: Some(2026),
        version: Some("TeX Live 2026".into()),
        bin_dir: Some(dir.display().to_string()),
        tools,
        perl_usable: true,
        miktex_auto_install: None,
        tectonic_version: None,
    }
}

/// Injecte une distribution dans le rapport d'environnement.
pub fn set_tex(core: &Core, tex: TexDistribution) {
    *core.env.write() = Some(EnvReport {
        items: vec![],
        tex,
        hardware: hardware(),
        detected_at_ms: now_ms(),
    });
}

pub fn finished(rec: &RecordingSink) -> Vec<CompileResult> {
    rec.of(cartouche_lib::ipc::events::COMPILE_FINISHED)
        .into_iter()
        .map(|v| serde_json::from_value(v).unwrap())
        .collect()
}
