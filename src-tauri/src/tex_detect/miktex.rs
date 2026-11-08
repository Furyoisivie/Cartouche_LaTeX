// SPDX-License-Identifier: GPL-3.0-or-later
//! Réglage MiKTeX `[MPM]AutoInstall` via `initexmf` (commande 10, TEX-07).

use std::path::Path;
use std::time::Duration;

use crate::ipc::types::MiktexAutoInstall;

/// `initexmf --show-config-value=[MPM]AutoInstall` : `0` = non, `1` = oui, `2` = demander.
pub fn parse_auto_install(out: &str) -> Option<MiktexAutoInstall> {
    match out.trim().lines().last()?.trim() {
        "0" | "no" | "false" => Some(MiktexAutoInstall::No),
        "1" | "yes" | "true" => Some(MiktexAutoInstall::Yes),
        "2" | "ask" => Some(MiktexAutoInstall::Ask),
        _ => None,
    }
}

pub fn mode_value(m: MiktexAutoInstall) -> &'static str {
    match m {
        MiktexAutoInstall::No => "0",
        MiktexAutoInstall::Yes => "1",
        MiktexAutoInstall::Ask => "2",
    }
}

pub async fn read_auto_install(initexmf: Option<&Path>) -> Option<MiktexAutoInstall> {
    let exe = initexmf?;
    let (_, out) = crate::proc::run_probe(
        exe,
        &["--show-config-value=[MPM]AutoInstall"],
        Duration::from_secs(5),
    )
    .await?;
    parse_auto_install(&out)
}

/// Écrit le réglage (sur clic explicite seulement). Renvoie le mode relu.
pub async fn write_auto_install(
    initexmf: &Path,
    mode: MiktexAutoInstall,
) -> Result<Option<MiktexAutoInstall>, String> {
    let arg = format!("--set-config-value=[MPM]AutoInstall={}", mode_value(mode));
    match crate::proc::run_probe(initexmf, &[&arg], Duration::from_secs(10)).await {
        Some((Some(0), _)) => Ok(read_auto_install(Some(initexmf)).await.or(Some(mode))),
        Some((code, out)) => Err(format!(
            "initexmf a échoué (code {code:?}) : {}",
            out.trim()
        )),
        None => Err("initexmf n'a pas répondu.".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse() {
        assert_eq!(parse_auto_install("1\r\n"), Some(MiktexAutoInstall::Yes));
        assert_eq!(parse_auto_install("2"), Some(MiktexAutoInstall::Ask));
        assert_eq!(parse_auto_install(""), None);
    }
}
