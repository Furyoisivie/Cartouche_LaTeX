// SPDX-License-Identifier: GPL-3.0-or-later
//! Lecture du format SyncTeX (version 1) : préambule, contenu par page, postambule.

use std::io::Read;

use crate::index::SynctexIndex;
use crate::model::*;
use crate::normalize_path;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReadError {
    /// Fichier vide ou en-tête absent.
    NotSynctex,
    /// Erreur de décompression.
    Gzip(String),
    /// Ligne inattendue (numéro de ligne, contenu tronqué).
    Format(usize, String),
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ReadError::NotSynctex => write!(f, "ce fichier n'est pas un fichier SyncTeX"),
            ReadError::Gzip(e) => write!(f, "décompression impossible : {e}"),
            ReadError::Format(l, s) => write!(f, "format SyncTeX inattendu à la ligne {l} : {s}"),
        }
    }
}

impl std::error::Error for ReadError {}

/// Options de lecture.
#[derive(Debug, Clone, Default)]
pub struct ReadOptions {
    /// Dossier de compilation, pour rendre absolus les chemins `Input:` relatifs.
    pub base_dir: Option<String>,
    /// Comparaison des chemins insensible à la casse (Windows).
    pub case_insensitive: bool,
}

/// Décompresse si nécessaire (signature gzip `1f 8b`).
pub fn decompress(bytes: &[u8]) -> Result<Vec<u8>, ReadError> {
    if bytes.len() >= 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        let mut out = Vec::with_capacity(bytes.len() * 6);
        flate2::read::MultiGzDecoder::new(bytes)
            .read_to_end(&mut out)
            .map_err(|e| ReadError::Gzip(e.to_string()))?;
        Ok(out)
    } else {
        Ok(bytes.to_vec())
    }
}

struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl<'a> Cursor<'a> {
    fn int(&mut self) -> Option<i64> {
        let s = self.s;
        let mut neg = false;
        if self.i < s.len() && (s[self.i] == b'-' || s[self.i] == b'+') {
            neg = s[self.i] == b'-';
            self.i += 1;
        }
        let start = self.i;
        let mut v: i64 = 0;
        while self.i < s.len() && s[self.i].is_ascii_digit() {
            v = v
                .saturating_mul(10)
                .saturating_add((s[self.i] - b'0') as i64);
            self.i += 1;
        }
        if self.i == start {
            return None;
        }
        Some(if neg { -v } else { v })
    }
    fn eat(&mut self, c: u8) -> bool {
        if self.i < self.s.len() && self.s[self.i] == c {
            self.i += 1;
            true
        } else {
            false
        }
    }
}

struct Conv {
    k: f64,
    xo: f64,
    yo: f64,
}

impl Conv {
    fn new(p: &Preamble) -> Self {
        let unit = if p.unit > 0.0 { p.unit } else { 1.0 };
        let mag = if p.magnification > 0.0 {
            p.magnification
        } else {
            1000.0
        };
        // sp -> pt TeX -> points PDF.
        // Comme synctex_parser.c : 65781.76 = 65536 * 72.27 / 72 ; les décalages
        // sont exprimés en sp, sans facteur d'unité.
        const SP_PER_BP: f64 = 65536.0 * 72.27 / 72.0;
        let k = unit * (mag / 1000.0) / SP_PER_BP;
        Self {
            k,
            xo: p.x_offset / SP_PER_BP,
            yo: p.y_offset / SP_PER_BP,
        }
    }
    fn x(&self, v: i64) -> f64 {
        v as f64 * self.k + self.xo
    }
    fn y(&self, v: i64) -> f64 {
        v as f64 * self.k + self.yo
    }
    fn len(&self, v: i64) -> f64 {
        v as f64 * self.k
    }
}

fn parse_float(s: &str) -> f64 {
    s.trim().parse::<f64>().unwrap_or(0.0)
}

/// Champs d'un enregistrement : tag, ligne, colonne, h, v, dimensions, nombre de dimensions.
type Record = (u32, u32, Option<u32>, i64, i64, [i64; 3], usize);

/// Lit un enregistrement `tag,line[,column]:h,v[:W[,H,D]]`.
fn parse_record(rest: &[u8]) -> Option<Record> {
    let mut c = Cursor { s: rest, i: 0 };
    let tag = c.int()?;
    if !c.eat(b',') {
        return None;
    }
    let line = c.int()?;
    let mut column = None;
    if c.eat(b',') {
        column = c.int();
    }
    if !c.eat(b':') {
        return None;
    }
    let h = c.int()?;
    if !c.eat(b',') {
        return None;
    }
    let v = c.int()?;
    let mut dims = [0i64; 3];
    let mut n = 0;
    if c.eat(b':') {
        dims[0] = c.int().unwrap_or(0);
        n = 1;
        while n < 3 && c.eat(b',') {
            dims[n] = c.int().unwrap_or(0);
            n += 1;
        }
    }
    let column = column.filter(|&c| c >= 0).map(|c| c as u32);
    Some((tag.max(0) as u32, line.max(0) as u32, column, h, v, dims, n))
}

/// Analyse le contenu SyncTeX (déjà décompressé).
pub fn parse_text(text: &[u8], opts: &ReadOptions) -> Result<SynctexIndex, ReadError> {
    let mut pre = Preamble {
        version: 0,
        output: None,
        magnification: 1000.0,
        unit: 1.0,
        x_offset: 0.0,
        y_offset: 0.0,
    };
    let mut inputs: Vec<InputFile> = Vec::new();
    let mut nodes: Vec<Node> = Vec::new();
    let mut lines = text.split(|&b| b == b'\n').enumerate();
    let mut saw_header = false;

    let add_input = |inputs: &mut Vec<InputFile>, rest: &str| {
        if let Some((tag, path)) = rest.split_once(':')
            && let Ok(tag) = tag.trim().parse::<u32>()
        {
            let path = path.trim_end_matches('\r');
            let norm = normalize_path(opts.base_dir.as_deref(), path, opts.case_insensitive);
            inputs.retain(|i| i.tag != tag);
            inputs.push(InputFile {
                tag,
                raw: path.to_string(),
                path: norm,
            });
        }
    };

    // Préambule.
    for (_, raw) in lines.by_ref() {
        let line = std::str::from_utf8(raw)
            .unwrap_or("")
            .trim_end_matches('\r');
        if let Some(v) = line.strip_prefix("SyncTeX Version:") {
            pre.version = v.trim().parse().unwrap_or(1);
            saw_header = true;
        } else if let Some(r) = line.strip_prefix("Input:") {
            add_input(&mut inputs, r);
        } else if let Some(r) = line.strip_prefix("Output:") {
            pre.output = Some(r.to_string());
        } else if let Some(r) = line.strip_prefix("Magnification:") {
            pre.magnification = parse_float(r);
        } else if let Some(r) = line.strip_prefix("Unit:") {
            pre.unit = parse_float(r);
        } else if let Some(r) = line.strip_prefix("X Offset:") {
            pre.x_offset = parse_float(r);
        } else if let Some(r) = line.strip_prefix("Y Offset:") {
            pre.y_offset = parse_float(r);
        } else if line.starts_with("Content:") {
            break;
        }
    }
    if !saw_header {
        return Err(ReadError::NotSynctex);
    }
    let conv = Conv::new(&pre);

    // Contenu.
    let mut page: u32 = 0;
    let mut stack: Vec<u32> = Vec::new();
    let mut page_count: u32 = 0;
    for (lineno, raw) in lines {
        let raw = raw.strip_suffix(b"\r").unwrap_or(raw);
        if raw.is_empty() {
            continue;
        }
        let first = raw[0];
        let rest = &raw[1..];
        match first {
            b'{' => {
                page = std::str::from_utf8(rest)
                    .ok()
                    .and_then(|s| s.trim().parse().ok())
                    .unwrap_or(page + 1);
                page_count = page_count.max(page);
                stack.clear();
            }
            b'}' => {
                stack.clear();
            }
            b']' | b')' | b'>' => {
                stack.pop();
            }
            b'[' | b'(' | b'<' | b'v' | b'h' | b'k' | b'g' | b'$' | b'x' => {
                let Some((tag, line, column, h, v, dims, n)) = parse_record(rest) else {
                    if first == b'v' || first == b'h' || first == b'x' {
                        // Lignes non reconnues du postambule ou d'extensions : ignorées.
                        continue;
                    }
                    return Err(ReadError::Format(
                        lineno + 1,
                        String::from_utf8_lossy(&raw[..raw.len().min(60)]).into_owned(),
                    ));
                };
                let kind = match first {
                    b'[' => NodeKind::VBox,
                    b'(' => NodeKind::HBox,
                    b'<' => NodeKind::Form,
                    b'v' => NodeKind::VoidVBox,
                    b'h' => NodeKind::VoidHBox,
                    b'k' => NodeKind::Kern,
                    b'g' => NodeKind::Glue,
                    b'$' => NodeKind::Math,
                    _ => NodeKind::Current,
                };
                let (width, height, depth) = if kind.is_box() && n >= 3 {
                    (conv.len(dims[0]), conv.len(dims[1]), conv.len(dims[2]))
                } else if kind == NodeKind::Kern && n >= 1 {
                    (conv.len(dims[0]), 0.0, 0.0)
                } else {
                    (0.0, 0.0, 0.0)
                };
                let node = Node {
                    kind,
                    tag,
                    line,
                    column,
                    page,
                    h: conv.x(h),
                    v: conv.y(v),
                    width,
                    height,
                    depth,
                    parent: stack.last().copied(),
                    level: stack.len() as u16,
                };
                let idx = nodes.len() as u32;
                nodes.push(node);
                if matches!(first, b'[' | b'(' | b'<') {
                    stack.push(idx);
                }
            }
            b'!' | b'f' => {}
            _ => {
                let s = std::str::from_utf8(raw).unwrap_or("");
                if let Some(r) = s.strip_prefix("Input:") {
                    add_input(&mut inputs, r);
                } else if s.starts_with("Postamble:") {
                    break;
                }
                // Autres lignes (extensions futures) ignorées.
            }
        }
    }
    Ok(SynctexIndex::build(pre, inputs, nodes, page_count))
}

/// Lit un fichier SyncTeX (compressé ou non) depuis ses octets.
pub fn parse_bytes(bytes: &[u8], opts: &ReadOptions) -> Result<SynctexIndex, ReadError> {
    if bytes.is_empty() {
        return Err(ReadError::NotSynctex);
    }
    let text = decompress(bytes)?;
    parse_text(&text, opts)
}
