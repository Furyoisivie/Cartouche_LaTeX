// SPDX-License-Identifier: GPL-3.0-or-later
//! Emplacements connus Windows (TEX-01). Le registre n'est pas requis : les
//! installateurs TeX Live et MiKTeX utilisent ces chemins par défaut.

use std::path::PathBuf;

use crate::proc::resolve::expand_env;

pub fn known_bin_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    for year in (2018..=2030).rev() {
        for arch in ["windows", "win64", "win32"] {
            v.push(PathBuf::from(format!("C:\\texlive\\{year}\\bin\\{arch}")));
        }
    }
    for p in [
        "%LOCALAPPDATA%\\Programs\\MiKTeX\\miktex\\bin\\x64",
        "%ProgramFiles%\\MiKTeX\\miktex\\bin\\x64",
        "%APPDATA%\\TinyTeX\\bin\\windows",
    ] {
        if let Some(x) = expand_env(p) {
            v.push(x);
        }
    }
    v
}
