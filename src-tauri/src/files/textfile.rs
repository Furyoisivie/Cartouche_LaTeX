// SPDX-License-Identifier: GPL-3.0-or-later
//! Décodage et encodage des fichiers texte (FS-01 à FS-04) : BOM, UTF-8
//! strict, repli Windows-1252 / ISO-8859-1, fins de ligne, hash xxh3-64.

use crate::ipc::types::{Eol, TextEncoding};

/// Hash du contenu disque (octets bruts), en hexadécimal sur 16 caractères.
pub fn hash_bytes(bytes: &[u8]) -> String {
    format!("{:016x}", xxhash_rust::xxh3::xxh3_64(bytes))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Decoded {
    /// Texte normalisé en `\n`, sans BOM.
    pub text: String,
    pub encoding: TextEncoding,
    pub eol: Eol,
    pub mixed_eol: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodeError {
    Binary,
    /// Décodage impossible dans l'encodage forcé.
    Encoding(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnencodableChar {
    pub line: u32,
    /// Colonne en unités UTF-16 (0-based).
    pub column: u32,
    pub ch: char,
}

/// Octet nul dans les 8 premiers Kio (hors UTF-16 avec BOM) : fichier binaire.
pub fn looks_binary(bytes: &[u8]) -> bool {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return false;
    }
    let n = bytes.len().min(8192);
    bytes[..n].contains(&0)
}

/// Encodage demandé par un commentaire `% !TeX encoding = ...` des premières lignes.
pub fn magic_encoding(bytes: &[u8]) -> Option<TextEncoding> {
    let head = &bytes[..bytes.len().min(4096)];
    let text = String::from_utf8_lossy(head);
    let m = texmeta::parse_magic(&text);
    let enc = m.encoding?.to_ascii_lowercase();
    match enc.as_str() {
        "latin1" | "latin-1" | "iso-8859-1" | "iso8859-1" | "isolatin" | "iso-latin-1" => {
            Some(TextEncoding::Iso8859_1)
        }
        "cp1252" | "windows-1252" | "ansinew" | "windows1252" => Some(TextEncoding::Windows1252),
        "utf8" | "utf-8" => Some(TextEncoding::Utf8),
        _ => None,
    }
}

fn eol_stats(text: &str) -> (Eol, bool) {
    let bytes = text.as_bytes();
    let mut crlf = 0usize;
    let mut lf = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            if i > 0 && bytes[i - 1] == b'\r' {
                crlf += 1;
            } else {
                lf += 1;
            }
        }
    }
    let eol = if crlf > lf { Eol::Crlf } else { Eol::Lf };
    (eol, crlf > 0 && lf > 0)
}

fn normalize_newlines(s: String) -> String {
    if s.contains('\r') {
        // CRLF -> LF ; un CR isolé est conservé (rare, et significatif).
        s.replace("\r\n", "\n")
    } else {
        s
    }
}

fn decode_single_byte(bytes: &[u8], enc: TextEncoding) -> String {
    match enc {
        TextEncoding::Iso8859_1 => bytes.iter().map(|&b| b as char).collect(),
        _ => {
            let (cow, _, _) = encoding_rs::WINDOWS_1252.decode(bytes);
            cow.into_owned()
        }
    }
}

fn decode_utf16le(bytes: &[u8]) -> Result<String, DecodeError> {
    if !bytes.len().is_multiple_of(2) {
        return Err(DecodeError::Encoding(
            "longueur impaire pour de l'UTF-16".into(),
        ));
    }
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    String::from_utf16(&units).map_err(|_| DecodeError::Encoding("UTF-16 invalide".into()))
}

/// Décode des octets bruts. `forced` impose l'encodage ("Rouvrir avec un autre encodage").
pub fn decode(bytes: &[u8], forced: Option<TextEncoding>) -> Result<Decoded, DecodeError> {
    let (raw, encoding) = match forced {
        Some(TextEncoding::Utf8Bom) | Some(TextEncoding::Utf8) => {
            let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]).unwrap_or(bytes);
            let s = std::str::from_utf8(body).map_err(|e| {
                DecodeError::Encoding(format!("UTF-8 invalide à l'octet {}", e.valid_up_to()))
            })?;
            let enc = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
                TextEncoding::Utf8Bom
            } else {
                forced.unwrap()
            };
            (s.to_string(), enc)
        }
        Some(TextEncoding::Utf16Le) => {
            let body = bytes.strip_prefix(&[0xFF, 0xFE][..]).unwrap_or(bytes);
            (decode_utf16le(body)?, TextEncoding::Utf16Le)
        }
        Some(enc @ (TextEncoding::Windows1252 | TextEncoding::Iso8859_1)) => {
            (decode_single_byte(bytes, enc), enc)
        }
        None => {
            if let Some(body) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF][..]) {
                match std::str::from_utf8(body) {
                    Ok(s) => (s.to_string(), TextEncoding::Utf8Bom),
                    Err(_) => {
                        return Err(DecodeError::Encoding("UTF-8 invalide malgré le BOM".into()));
                    }
                }
            } else if let Some(body) = bytes.strip_prefix(&[0xFF, 0xFE][..]) {
                (decode_utf16le(body)?, TextEncoding::Utf16Le)
            } else {
                if looks_binary(bytes) {
                    return Err(DecodeError::Binary);
                }
                match magic_encoding(bytes) {
                    Some(enc @ (TextEncoding::Windows1252 | TextEncoding::Iso8859_1)) => {
                        (decode_single_byte(bytes, enc), enc)
                    }
                    _ => match std::str::from_utf8(bytes) {
                        Ok(s) => (s.to_string(), TextEncoding::Utf8),
                        Err(_) => {
                            let mut det = chardetng::EncodingDetector::new(
                                chardetng::Iso2022JpDetection::Deny,
                            );
                            det.feed(bytes, true);
                            let guess = det.guess(Some(b"fr"), chardetng::Utf8Detection::Deny);
                            // chardetng ne distingue pas ISO-8859-1 (traité comme windows-1252 par le WHATWG) :
                            // ISO-8859-1 seulement si aucun octet 0x80..0x9F n'apparaît et que la détection
                            // n'a pas reconnu un autre encodage occidental.
                            let enc = if guess == encoding_rs::WINDOWS_1252
                                && !bytes.iter().any(|b| (0x80..=0x9F).contains(b))
                            {
                                TextEncoding::Iso8859_1
                            } else {
                                TextEncoding::Windows1252
                            };
                            (decode_single_byte(bytes, enc), enc)
                        }
                    },
                }
            }
        }
    };
    let (eol, mixed_eol) = eol_stats(&raw);
    Ok(Decoded {
        text: normalize_newlines(raw),
        encoding,
        eol,
        mixed_eol,
    })
}

/// Ligne UTF-8 coupée au milieu d'un caractère par le repli des lignes du
/// journal (`max_print_line`) : octets de continuation en tête et/ou séquence
/// incomplète en fin, le reste étant de l'UTF-8 valide.
fn utf8_cut_by_wrap(body: &[u8]) -> bool {
    let lead = body
        .iter()
        .take(3)
        .take_while(|b| (0x80..=0xBF).contains(*b))
        .count();
    match std::str::from_utf8(&body[lead..]) {
        Ok(_) => lead > 0,
        Err(e) => e.error_len().is_none(),
    }
}

/// Décode une ligne produite par un outil TeX (sortie console, `.log`, `.blg`,
/// `.ilg`) (M-4) : UTF-8 strict, sinon Windows-1252 (anciens MiKTeX, noms de
/// fichiers accentués écrits dans la page de code ANSI). Une ligne UTF-8 dont
/// un caractère a été coupé par le repli à 79 octets reste décodée en UTF-8
/// (caractère de remplacement aux bords seulement). La fin de ligne (`\n`,
/// `\r\n`) est ignorée pour la décision et conservée dans le résultat.
pub fn decode_tool_line(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut body = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    body = body.strip_suffix(b"\r").unwrap_or(body);
    if utf8_cut_by_wrap(body) {
        String::from_utf8_lossy(bytes)
    } else {
        encoding_rs::WINDOWS_1252
            .decode_without_bom_handling(bytes)
            .0
    }
}

/// Décode un fichier produit par un outil TeX ligne par ligne (voir
/// [`decode_tool_line`]) : un journal peut mêler des lignes UTF-8 (contenu des
/// sources) et Windows-1252 (chemins fournis par le système).
pub fn decode_tool_output(bytes: &[u8]) -> std::borrow::Cow<'_, str> {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return std::borrow::Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(bytes.len() + bytes.len() / 8);
    for (i, line) in bytes.split(|&b| b == b'\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(&decode_tool_line(line));
    }
    std::borrow::Cow::Owned(out)
}

fn position_of(text: &str, byte_idx: usize) -> (u32, u32) {
    let before = &text[..byte_idx];
    let line = before.matches('\n').count() as u32 + 1;
    let line_start = before.rfind('\n').map(|i| i + 1).unwrap_or(0);
    let col = text[line_start..byte_idx].encode_utf16().count() as u32;
    (line, col)
}

fn representable(c: char, encoding: TextEncoding) -> bool {
    match encoding {
        TextEncoding::Utf8 | TextEncoding::Utf8Bom | TextEncoding::Utf16Le => true,
        TextEncoding::Iso8859_1 => (c as u32) <= 0xFF,
        TextEncoding::Windows1252 => {
            if c.is_ascii() {
                return true;
            }
            let mut buf = [0u8; 4];
            let (_, _, had_err) = encoding_rs::WINDOWS_1252.encode(c.encode_utf8(&mut buf));
            !had_err
        }
    }
}

/// Premier caractère non représentable dans `encoding` (position dans `text`).
pub fn first_unencodable(text: &str, encoding: TextEncoding) -> Option<UnencodableChar> {
    let (i, ch) = text
        .char_indices()
        .find(|&(_, c)| !representable(c, encoding))?;
    let (line, column) = position_of(text, i);
    Some(UnencodableChar { line, column, ch })
}

/// Encode un texte (normalisé en `\n`) dans l'encodage et le style de fin de ligne demandés.
pub fn encode(text: &str, encoding: TextEncoding, eol: Eol) -> Result<Vec<u8>, UnencodableChar> {
    if let Some(u) = first_unencodable(text, encoding) {
        return Err(u);
    }
    let with_eol: std::borrow::Cow<'_, str> = match eol {
        Eol::Lf => std::borrow::Cow::Borrowed(text),
        Eol::Crlf => {
            // Ne double pas un CRLF déjà présent.
            let mut s = String::with_capacity(text.len() + text.len() / 30);
            let mut prev = '\0';
            for c in text.chars() {
                if c == '\n' && prev != '\r' {
                    s.push('\r');
                }
                s.push(c);
                prev = c;
            }
            std::borrow::Cow::Owned(s)
        }
    };
    let s = with_eol.as_ref();
    Ok(match encoding {
        TextEncoding::Utf8 => s.as_bytes().to_vec(),
        TextEncoding::Utf8Bom => {
            let mut v = vec![0xEF, 0xBB, 0xBF];
            v.extend_from_slice(s.as_bytes());
            v
        }
        TextEncoding::Utf16Le => {
            let mut v = vec![0xFF, 0xFE];
            for u in s.encode_utf16() {
                v.extend_from_slice(&u.to_le_bytes());
            }
            v
        }
        TextEncoding::Iso8859_1 => s.chars().map(|c| c as u32 as u8).collect(),
        TextEncoding::Windows1252 => encoding_rs::WINDOWS_1252.encode(s).0.into_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tool_line_cp1252_fallback() {
        // « Mémoire » en Windows-1252 (é = E9) : plus de U+FFFD (M-4).
        assert_eq!(
            decode_tool_line(b"(./M\xE9moire.tex\r\n"),
            "(./Mémoire.tex\r\n"
        );
        assert_eq!(decode_tool_line(b"\x80 \xAB x \xBB"), "€ « x »");
        // UTF-8 valide : inchangé, sans copie.
        let utf8 = "(./Mémoire.tex\n".as_bytes();
        assert!(matches!(
            decode_tool_line(utf8),
            std::borrow::Cow::Borrowed(_)
        ));
        // Caractère UTF-8 coupé par le repli à 79 octets : reste de l'UTF-8.
        assert_eq!(
            decode_tool_line(b"abc \xC3\xA9t\xC3\n"),
            "abc \u{e9}t\u{FFFD}\n"
        );
        assert_eq!(decode_tool_line(b"\xA9t\xC3\xA9"), "\u{FFFD}t\u{e9}");
    }

    #[test]
    fn tool_output_decides_per_line() {
        let bytes = b"(./M\xE9moire.tex\nPackage: caf\xC3\xA9\n";
        assert_eq!(decode_tool_output(bytes), "(./Mémoire.tex\nPackage: café\n");
    }

    #[test]
    fn utf8_bom_crlf_roundtrip() {
        let bytes = b"\xEF\xBB\xBF\\section{\xC3\xA9t\xC3\xA9}\r\nligne\r\n";
        let d = decode(bytes, None).unwrap();
        assert_eq!(d.encoding, TextEncoding::Utf8Bom);
        assert_eq!(d.eol, Eol::Crlf);
        assert!(!d.mixed_eol);
        assert_eq!(d.text, "\\section{été}\nligne\n");
        assert_eq!(encode(&d.text, d.encoding, d.eol).unwrap(), bytes);
    }

    #[test]
    fn cp1252_detected() {
        // "Été € … œ" en windows-1252 (0x80 = €, 0x85 = …, 0x9C = œ).
        let bytes = b"\xC9t\xE9 \x80 \x85 \x9C\n";
        let d = decode(bytes, None).unwrap();
        assert_eq!(d.encoding, TextEncoding::Windows1252);
        assert_eq!(d.text, "Été € … œ\n");
        assert_eq!(encode(&d.text, d.encoding, d.eol).unwrap(), bytes);
    }

    #[test]
    fn latin1_without_c1_bytes() {
        let bytes = b"caf\xE9 cr\xE8me\n";
        let d = decode(bytes, None).unwrap();
        assert_eq!(d.encoding, TextEncoding::Iso8859_1);
        assert_eq!(d.text, "café crème\n");
    }

    #[test]
    fn magic_comment_forces_encoding() {
        let bytes = b"% !TeX encoding = cp1252\nna\xEFve\n";
        let d = decode(bytes, None).unwrap();
        assert_eq!(d.encoding, TextEncoding::Windows1252);
        assert!(d.text.contains("naïve"));
        // Un fichier UTF-8 valide reste interprété selon le commentaire.
        let d = decode("% !TeX encoding = latin1\nabc\n".as_bytes(), None).unwrap();
        assert_eq!(d.encoding, TextEncoding::Iso8859_1);
    }

    #[test]
    fn binary_detection() {
        assert_eq!(
            decode(b"%PDF-1.5\n\x00\x01\x02", None),
            Err(DecodeError::Binary)
        );
        let mut u16 = vec![0xFF, 0xFE];
        for u in "é\r\n".encode_utf16() {
            u16.extend_from_slice(&u.to_le_bytes());
        }
        let d = decode(&u16, None).unwrap();
        assert_eq!(
            (d.encoding, d.text.as_str(), d.eol),
            (TextEncoding::Utf16Le, "é\n", Eol::Crlf)
        );
        assert_eq!(encode(&d.text, d.encoding, d.eol).unwrap(), u16);
    }

    #[test]
    fn mixed_eol() {
        let d = decode(b"a\r\nb\nc\r\n", None).unwrap();
        assert_eq!(d.eol, Eol::Crlf);
        assert!(d.mixed_eol);
        assert_eq!(d.text, "a\nb\nc\n");
    }

    #[test]
    fn unencodable_reports_position() {
        let e = encode("ligne 1\nab𝔸c\n", TextEncoding::Windows1252, Eol::Crlf).unwrap_err();
        assert_eq!((e.line, e.column, e.ch), (2, 2, '𝔸'));
        assert!(encode("€ et …", TextEncoding::Windows1252, Eol::Lf).is_ok());
        let e = encode("x €", TextEncoding::Iso8859_1, Eol::Lf).unwrap_err();
        assert_eq!((e.line, e.column), (1, 2));
    }

    #[test]
    fn forced_decoding() {
        let d = decode("é".as_bytes(), Some(TextEncoding::Windows1252)).unwrap();
        assert_eq!(d.text, "Ã©");
        assert!(decode(b"\xE9", Some(TextEncoding::Utf8)).is_err());
    }
}
