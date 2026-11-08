// SPDX-License-Identifier: GPL-3.0-or-later
//! Protocole d'URI `cartouche` (3.4.7) : adaptation de [`super::pdf_cache::handle`] à Tauri.

use std::sync::Arc;

use super::pdf_cache::{PdfCache, handle};

pub fn respond(
    cache: &Arc<PdfCache>,
    request: &tauri::http::Request<Vec<u8>>,
) -> tauri::http::Response<Vec<u8>> {
    let range = request.headers().get("range").and_then(|v| v.to_str().ok());
    let r = handle(
        cache,
        request.method().as_str(),
        request.uri().path(),
        range,
    );
    let mut b = tauri::http::Response::builder().status(r.status);
    for (k, v) in &r.headers {
        b = b.header(*k, v);
    }
    b.body(r.body.to_vec()).unwrap_or_else(|_| {
        tauri::http::Response::builder()
            .status(500)
            .body(Vec::new())
            .unwrap()
    })
}
