// SPDX-License-Identifier: GPL-3.0-or-later
// Pas de console en release sous Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Horodatage pris en première instruction (PERF-01).
    let start = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0);
    cartouche_lib::run(start);
}
