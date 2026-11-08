// SPDX-License-Identifier: GPL-3.0-or-later
//! Emplacements connus Linux et macOS (TEX-01).

use std::path::PathBuf;

pub fn known_bin_dirs() -> Vec<PathBuf> {
    let mut v = Vec::new();
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64-linux"
    } else {
        "x86_64-linux"
    };
    for year in (2018..=2030).rev() {
        v.push(PathBuf::from(format!(
            "/usr/local/texlive/{year}/bin/{arch}"
        )));
        if cfg!(target_os = "macos") {
            v.push(PathBuf::from(format!(
                "/usr/local/texlive/{year}/bin/universal-darwin"
            )));
        }
    }
    if cfg!(target_os = "macos") {
        v.push(PathBuf::from("/Library/TeX/texbin"));
    }
    if let Some(h) = dirs::home_dir() {
        v.push(h.join(".TinyTeX/bin").join(arch));
    }
    v.push(PathBuf::from("/usr/bin"));
    v
}
