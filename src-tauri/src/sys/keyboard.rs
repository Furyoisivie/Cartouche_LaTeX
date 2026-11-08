// SPDX-License-Identifier: GPL-3.0-or-later
//! Disposition clavier (section 2 point 3) : KLID Windows (`GetKeyboardLayoutNameW`).

use crate::ipc::types::{KeyboardFamily, KeyboardLayoutInfo};

/// Famille d'une disposition à partir de son KLID (8 chiffres hexadécimaux).
pub fn family_of(klid: &str) -> KeyboardFamily {
    let k = klid.to_ascii_uppercase();
    // Identifiant de langue : 4 derniers chiffres.
    let lang = if k.len() >= 4 {
        &k[k.len() - 4..]
    } else {
        k.as_str()
    };
    match (k.as_str(), lang) {
        // Français (France), belge, Luxembourg, Monaco : AZERTY ; le français canadien (0C0C, 1009) est QWERTY.
        (_, "040C") | (_, "080C") | (_, "140C") | (_, "180C") => KeyboardFamily::AzertyFr,
        // Anglais (États-Unis), États-Unis international.
        ("00000409", _) | ("00020409", _) => KeyboardFamily::QwertyUs,
        _ => KeyboardFamily::Other,
    }
}

#[cfg(windows)]
pub fn detect() -> KeyboardLayoutInfo {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayoutNameW;
    let mut buf = [0u16; 9];
    let ok = unsafe { GetKeyboardLayoutNameW(&mut buf) }.is_ok();
    if !ok {
        return KeyboardLayoutInfo {
            klid: None,
            family: KeyboardFamily::Other,
        };
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(8);
    let klid = String::from_utf16_lossy(&buf[..len]);
    KeyboardLayoutInfo {
        family: family_of(&klid),
        klid: Some(klid),
    }
}

#[cfg(not(windows))]
pub fn detect() -> KeyboardLayoutInfo {
    // Repli : variable XKB ou langue de l'environnement.
    let lang = std::env::var("XKB_DEFAULT_LAYOUT")
        .or_else(|_| std::env::var("LANG"))
        .unwrap_or_default()
        .to_lowercase();
    let family = if lang.starts_with("fr") {
        KeyboardFamily::AzertyFr
    } else if lang.starts_with("us") || lang.starts_with("en_us") {
        KeyboardFamily::QwertyUs
    } else {
        KeyboardFamily::Other
    };
    KeyboardLayoutInfo { klid: None, family }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn families() {
        assert_eq!(family_of("0000040C"), KeyboardFamily::AzertyFr);
        assert_eq!(family_of("0000080c"), KeyboardFamily::AzertyFr);
        assert_eq!(family_of("00000409"), KeyboardFamily::QwertyUs);
        assert_eq!(family_of("00001009"), KeyboardFamily::Other);
        assert_eq!(family_of("00000407"), KeyboardFamily::Other);
    }
}
