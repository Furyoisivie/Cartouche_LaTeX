// SPDX-License-Identifier: GPL-3.0-or-later
//! Téléchargement de Tectonic sur clic (TEX-06) : URL et SHA-256 épinglés,
//! vérification avant extraction, annulable, sans reprise.

use std::io::Read;
use std::path::{Path, PathBuf};

use futures_util::StreamExt;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;

use crate::ipc::error::{ErrorCode, IpcError};

pub const VERSION: &str = "0.17.0";

/// Archive officielle Windows x64 (vérifiée le 8 novembre 2026 : 21 060 223 octets).
pub const WINDOWS_URL: &str = "https://github.com/tectonic-typesetting/tectonic/releases/download/tectonic%400.17.0/tectonic-0.17.0-x86_64-pc-windows-msvc.zip";
pub const WINDOWS_SHA256: &str = "f61ce51f0b0ade1015b7de7ef368541c5424e9756ecbd0d7af97d6d48030845f";

/// Archive à télécharger pour la plateforme courante.
#[derive(Debug, Clone)]
pub struct Artifact {
    pub url: String,
    pub sha256: String,
    pub exe_name: String,
}

pub fn artifact() -> Option<Artifact> {
    if cfg!(all(windows, target_arch = "x86_64")) {
        Some(Artifact {
            url: WINDOWS_URL.into(),
            sha256: WINDOWS_SHA256.into(),
            exe_name: "tectonic.exe".into(),
        })
    } else {
        // Non livré hors Windows au MVP.
        None
    }
}

pub fn install_dir(tools_dir: &Path) -> PathBuf {
    tools_dir.join("tectonic")
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// Télécharge, vérifie et extrait. `progress(received, total)` est appelé à chaque bloc.
pub async fn download(
    client: &reqwest::Client,
    art: &Artifact,
    dest_dir: &Path,
    cancel: CancellationToken,
    mut progress: impl FnMut(u64, Option<u64>),
) -> Result<PathBuf, IpcError> {
    let resp = tokio::select! {
        r = client.get(&art.url).send() => r,
        _ = cancel.cancelled() => return Err(IpcError::cancelled()),
    }
    .map_err(|e| {
        IpcError::new(
            ErrorCode::Network,
            format!("Téléchargement de Tectonic impossible : {e}"),
        )
    })?;
    if !resp.status().is_success() {
        return Err(IpcError::new(
            ErrorCode::Network,
            format!(
                "Téléchargement de Tectonic impossible : HTTP {}",
                resp.status()
            ),
        ));
    }
    let total = resp.content_length();
    let mut stream = resp.bytes_stream();
    let mut buf: Vec<u8> = Vec::with_capacity(total.unwrap_or(0) as usize);
    loop {
        let next = tokio::select! {
            n = stream.next() => n,
            _ = cancel.cancelled() => return Err(IpcError::cancelled()),
        };
        match next {
            None => break,
            Some(Ok(chunk)) => {
                buf.extend_from_slice(&chunk);
                progress(buf.len() as u64, total);
            }
            Some(Err(e)) => {
                return Err(IpcError::new(
                    ErrorCode::Network,
                    format!("Téléchargement interrompu : {e}"),
                ));
            }
        }
    }
    let got = sha256_hex(&buf);
    if !got.eq_ignore_ascii_case(&art.sha256) {
        return Err(IpcError::new(
            ErrorCode::Integrity,
            "L'archive de Tectonic téléchargée ne correspond pas à l'empreinte attendue. Rien n'a été installé.",
        ));
    }
    std::fs::create_dir_all(dest_dir)
        .map_err(|e| IpcError::io(&e, "Création du dossier d'outils impossible"))?;
    let exe_bytes = extract_exe(&buf, &art.exe_name)?;
    let target = dest_dir.join(&art.exe_name);
    crate::files::atomic::write_atomic(&target, &exe_bytes)
        .map_err(|e| IpcError::io(&e, "Installation de Tectonic impossible"))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755));
    }
    Ok(target)
}

fn extract_exe(zip_bytes: &[u8], exe_name: &str) -> Result<Vec<u8>, IpcError> {
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|e| {
        IpcError::new(
            ErrorCode::Integrity,
            format!("Archive de Tectonic illisible : {e}"),
        )
    })?;
    for i in 0..zip.len() {
        let mut f = zip
            .by_index(i)
            .map_err(|e| IpcError::new(ErrorCode::Integrity, e.to_string()))?;
        let name = f
            .name()
            .map(|n| n.rsplit('/').next().unwrap_or("").to_string())
            .unwrap_or_default();
        if name.eq_ignore_ascii_case(exe_name) {
            let mut out = Vec::with_capacity(f.size() as usize);
            f.read_to_end(&mut out)
                .map_err(|e| IpcError::io(&e, "Extraction de Tectonic impossible"))?;
            return Ok(out);
        }
    }
    Err(IpcError::new(
        ErrorCode::Integrity,
        format!("{exe_name} absent de l'archive."),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn make_zip() -> Vec<u8> {
        let mut buf = std::io::Cursor::new(Vec::new());
        {
            let mut w = zip::ZipWriter::new(&mut buf);
            w.start_file("tectonic.exe", zip::write::SimpleFileOptions::default())
                .unwrap();
            w.write_all(b"MZ fake tectonic").unwrap();
            w.finish().unwrap();
        }
        buf.into_inner()
    }

    #[tokio::test]
    async fn verified_download_and_extract() {
        let server = MockServer::start().await;
        let z = make_zip();
        Mock::given(method("GET"))
            .and(path("/t.zip"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(z.clone()))
            .mount(&server)
            .await;
        let d = tempfile::tempdir().unwrap();
        let art = Artifact {
            url: format!("{}/t.zip", server.uri()),
            sha256: sha256_hex(&z),
            exe_name: "tectonic.exe".into(),
        };
        let mut calls = 0;
        let p = download(
            &reqwest::Client::new(),
            &art,
            d.path(),
            CancellationToken::new(),
            |_, _| calls += 1,
        )
        .await
        .unwrap();
        assert_eq!(std::fs::read(p).unwrap(), b"MZ fake tectonic");
        assert!(calls >= 1);
    }

    #[tokio::test]
    async fn integrity_failure_installs_nothing() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(make_zip()))
            .mount(&server)
            .await;
        let d = tempfile::tempdir().unwrap();
        let art = Artifact {
            url: format!("{}/t.zip", server.uri()),
            sha256: "00".repeat(32),
            exe_name: "tectonic.exe".into(),
        };
        let e = download(
            &reqwest::Client::new(),
            &art,
            &d.path().join("t"),
            CancellationToken::new(),
            |_, _| {},
        )
        .await
        .unwrap_err();
        assert_eq!(e.code, ErrorCode::Integrity);
        assert!(!d.path().join("t").exists());
    }

    #[tokio::test]
    async fn cancel_and_http_error() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/slow"))
            .respond_with(ResponseTemplate::new(200).set_delay(std::time::Duration::from_secs(5)))
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .and(path("/404"))
            .respond_with(ResponseTemplate::new(404))
            .mount(&server)
            .await;
        let d = tempfile::tempdir().unwrap();
        let tok = CancellationToken::new();
        let t2 = tok.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            t2.cancel();
        });
        let art = Artifact {
            url: format!("{}/slow", server.uri()),
            sha256: String::new(),
            exe_name: "tectonic.exe".into(),
        };
        assert_eq!(
            download(&reqwest::Client::new(), &art, d.path(), tok, |_, _| {})
                .await
                .unwrap_err()
                .code,
            ErrorCode::Cancelled
        );
        let art = Artifact {
            url: format!("{}/404", server.uri()),
            ..art
        };
        assert_eq!(
            download(
                &reqwest::Client::new(),
                &art,
                d.path(),
                CancellationToken::new(),
                |_, _| {}
            )
            .await
            .unwrap_err()
            .code,
            ErrorCode::Network
        );
    }

    #[test]
    fn pinned_hash_format() {
        assert_eq!(WINDOWS_SHA256.len(), 64);
        assert!(WINDOWS_URL.contains(VERSION));
    }
}
