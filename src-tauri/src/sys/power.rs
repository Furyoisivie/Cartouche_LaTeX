// SPDX-License-Identifier: GPL-3.0-or-later
//! Alimentation (`GetSystemPowerStatus`), sondée toutes les 60 s.

use crate::ipc::types::PowerEvent;

#[cfg(windows)]
pub fn status() -> PowerEvent {
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return PowerEvent {
            on_battery: false,
            power_saver: false,
        };
    }
    // ACLineStatus : 0 = batterie, 1 = secteur, 255 = inconnu ; SystemStatusFlag : 1 = économiseur actif.
    PowerEvent {
        on_battery: s.ACLineStatus == 0,
        power_saver: s.SystemStatusFlag == 1,
    }
}

#[cfg(not(windows))]
pub fn status() -> PowerEvent {
    // Linux : /sys/class/power_supply/*/online pour le secteur.
    let mut on_battery = false;
    if let Ok(rd) = std::fs::read_dir("/sys/class/power_supply") {
        let mut any_ac = false;
        let mut ac_online = false;
        for e in rd.flatten() {
            let p = e.path();
            if std::fs::read_to_string(p.join("type"))
                .map(|t| t.trim() == "Mains")
                .unwrap_or(false)
            {
                any_ac = true;
                ac_online |= std::fs::read_to_string(p.join("online"))
                    .map(|t| t.trim() == "1")
                    .unwrap_or(false);
            }
        }
        on_battery = any_ac && !ac_online;
    }
    PowerEvent {
        on_battery,
        power_saver: false,
    }
}

pub const POLL_SECS: u64 = 60;
