// SPDX-License-Identifier: GPL-3.0-or-later
//! Repli sur le binaire `synctex` (SYN-06) : `view` et `edit`, analyse de la sortie.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::ipc::error::IpcError;
use crate::ipc::types::PdfRect;

/// Analyse la sortie de `synctex view` : blocs `Page:`, `h:`, `v:`, `W:`, `H:`
/// (h, v = coin inférieur gauche de la boîte, en bp, origine en haut à gauche).
pub fn parse_view(out: &str) -> Vec<PdfRect> {
    let mut rects = Vec::new();
    let mut page: Option<u32> = None;
    let (mut h, mut v, mut w) = (None::<f64>, None::<f64>, None::<f64>);
    for line in out.lines() {
        let Some((k, val)) = line.split_once(':') else {
            continue;
        };
        let val = val.trim();
        match k.trim() {
            "Page" => {
                page = val.parse().ok();
                h = None;
                v = None;
                w = None;
            }
            "h" => h = val.parse().ok(),
            "v" => v = val.parse().ok(),
            "W" => w = val.parse().ok(),
            "H" => {
                if let (Some(p), Some(h), Some(v), Some(w), Ok(hh)) =
                    (page, h, v, w, val.parse::<f64>())
                {
                    rects.push(PdfRect {
                        page: p,
                        x: h,
                        y: v - hh,
                        width: w,
                        height: hh,
                    });
                }
            }
            _ => {}
        }
    }
    rects
}

/// Analyse la sortie de `synctex edit` : `Input:`, `Line:`, `Column:`.
pub fn parse_edit(out: &str, base: &Path) -> Option<(PathBuf, u32, Option<u32>)> {
    let mut input = None;
    let mut line = None;
    let mut column = None;
    for l in out.lines() {
        if let Some(v) = l.strip_prefix("Input:") {
            input.get_or_insert_with(|| v.trim().to_string());
        } else if let Some(v) = l.strip_prefix("Line:") {
            line = line.or(v.trim().parse::<i64>().ok());
        } else if let Some(v) = l.strip_prefix("Column:") {
            column = column.or(v.trim().parse::<i64>().ok());
        }
    }
    let input = input?;
    let line = line.filter(|&l| l > 0)? as u32;
    let p = PathBuf::from(synctex::normalize_path(
        Some(&base.to_string_lossy()),
        &input,
        false,
    ));
    Some((p, line, column.filter(|&c| c >= 0).map(|c| c as u32)))
}

pub async fn view(
    cli: &Path,
    pdf: &Path,
    src: &Path,
    line: u32,
    col: u32,
    cwd: &Path,
) -> Result<Vec<PdfRect>, IpcError> {
    let i = format!("{line}:{col}:{}", src.to_string_lossy());
    let o = pdf.to_string_lossy().into_owned();
    let out = run(cli, &["view", "-i", &i, "-o", &o], cwd).await?;
    Ok(parse_view(&out))
}

pub async fn edit(
    cli: &Path,
    pdf: &Path,
    page: u32,
    x: f64,
    y: f64,
    base: &Path,
) -> Result<Option<(PathBuf, u32, Option<u32>)>, IpcError> {
    let o = format!("{page}:{x:.2}:{y:.2}:{}", pdf.to_string_lossy());
    let out = run(cli, &["edit", "-o", &o], base).await?;
    Ok(parse_edit(&out, base))
}

async fn run(cli: &Path, args: &[&str], cwd: &Path) -> Result<String, IpcError> {
    let spec = crate::proc::spawn::SpawnSpec {
        program: cli.to_path_buf(),
        args: args.iter().map(|a| a.into()).collect(),
        cwd: cwd.to_path_buf(),
        stdin_null: true,
        ..Default::default()
    };
    let child = crate::proc::spawn::spawn(&spec).map_err(|e| {
        IpcError::new(
            crate::ipc::error::ErrorCode::SpawnFailed,
            format!("Lancement de synctex impossible : {e}"),
        )
    })?;
    match tokio::time::timeout(
        Duration::from_secs(5),
        Box::into_pin(child.wait_with_output()),
    )
    .await
    {
        Ok(Ok(o)) => Ok(String::from_utf8_lossy(&o.stdout).into_owned()),
        Ok(Err(e)) => Err(IpcError::internal(format!(
            "Lancement de synctex impossible : {e}"
        ))),
        Err(_) => Err(IpcError::new(
            crate::ipc::error::ErrorCode::Timeout,
            "synctex n'a pas répondu en 5 s.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_outputs() {
        let view = "This is SyncTeX command line utility, version 1.5\nSyncTeX result begin\nOutput:/p/main.pdf\nPage:1\nx:133.768356\ny:150.611435\nh:133.768356\nv:152.611435\nW:343.711060\nH:9.962640\nbefore:\noffset:0\nmiddle:\nafter:\nSyncTeX result end\n";
        let r = parse_view(view);
        assert_eq!(r.len(), 1);
        assert!((r[0].y - (152.611435 - 9.962640)).abs() < 1e-6);
        let edit = "SyncTeX result begin\nOutput:/p/main.pdf\nInput:/p/./chap/a.tex\nLine:42\nColumn:-1\nOffset:0\nContext:\nSyncTeX result end\n";
        let (p, l, c) = parse_edit(edit, Path::new("/p")).unwrap();
        assert_eq!((p, l, c), (PathBuf::from("/p/chap/a.tex"), 42, None));
        assert!(
            parse_edit(
                "SyncTeX result begin\nSyncTeX result end\n",
                Path::new("/p")
            )
            .is_none()
        );
    }
}
