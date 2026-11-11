// SPDX-License-Identifier: GPL-3.0-or-later
//! Base de connaissances locale pour Cartouche (Palier 2, tranche A).
//!
//! Un fichier SQLite par base. FTS5 inclus (bundled). La recherche
//! vectorielle (`sqlite-vec`) arrive en tranche B : les colonnes et
//! l'API sont déjà pensées pour la recevoir, mais aucune extension
//! n'est chargée ici.
//!
//! Garanties :
//! - l'ingestion est idempotente sur `(source_kind, source_path, content_hash)`,
//! - le texte stocké est normalisé en UTF-8, fins de ligne LF,
//! - aucune donnée ne quitte le fichier SQLite ouvert.

use std::borrow::Cow;
use std::path::Path;
use std::sync::Once;
use std::time::SystemTime;

use rusqlite::params;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use thiserror::Error;

pub mod ingest;
mod schema;

#[cfg(test)]
mod tests;

/// Dimension des vecteurs stockés (nomic-embed-text). Changer de modèle
/// demandera une migration qui recrée `doc_vec` sous un autre nom.
pub const EMBEDDING_DIM: usize = 768;

/// Enregistre `sqlite-vec` comme extension auto-chargée pour toutes les
/// connexions SQLite ouvertes dans ce processus. Idempotent.
fn ensure_vec_registered() {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        // SAFETY : la crate `sqlite-vec` expose `sqlite3_vec_init` avec une
        // signature `extern "C" fn(...) -> i32` identique à l'« entry point »
        // attendu par SQLite (xEntryPoint). `transmute` recadre juste l'ABI
        // pour matcher la signature de `sqlite3_auto_extension`, qui est
        // stable et documentée.
        type EntryFn = unsafe extern "C" fn(
            *mut rusqlite::ffi::sqlite3,
            *mut *mut std::os::raw::c_char,
            *const rusqlite::ffi::sqlite3_api_routines,
        ) -> std::os::raw::c_int;
        unsafe {
            let entry: EntryFn = std::mem::transmute(sqlite_vec::sqlite3_vec_init as *const ());
            rusqlite::ffi::sqlite3_auto_extension(Some(entry));
        }
    });
}

#[derive(Debug, Error)]
pub enum KbError {
    #[error("SQLite : {0}")]
    Sql(#[from] rusqlite::Error),
    #[error("entrée invalide : {0}")]
    Invalid(String),
}

pub type Result<T> = std::result::Result<T, KbError>;

/// Document à ingérer.
#[derive(Debug, Clone)]
pub struct Document<'a> {
    pub source_kind: &'a str,
    pub source_path: &'a str,
    pub title: Option<&'a str>,
    pub content: Cow<'a, str>,
    pub meta: Cow<'a, [(&'a str, &'a str)]>,
}

/// Résultat d'une recherche. Le score est le BM25 inversé (plus élevé = plus
/// pertinent) pour `search_fts`, et un score cosine (1 - distance) pour
/// `search_vec` à venir.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SearchHit {
    pub doc_id: i64,
    pub source_kind: String,
    pub source_path: String,
    pub title: Option<String>,
    pub snippet: String,
    pub score: f32,
    pub meta: Vec<(String, String)>,
}

/// Métadonnées d'un document, voir [`Kb::meta_by_source_kind`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DocMeta {
    pub source_path: String,
    pub meta: Vec<(String, String)>,
}

impl DocMeta {
    /// Valeur d'une clé, si présente.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.meta
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KbStats {
    pub documents: u64,
    pub by_source_kind: Vec<(String, u64)>,
    pub bytes_total: u64,
}

/// Résultat agrégé d'une campagne d'ingestion (tranche C utilisera ceci).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct IngestionSummary {
    pub added: u64,
    pub updated: u64,
    pub skipped_same: u64,
    pub errors: u64,
}

pub struct Kb {
    conn: Connection,
}

impl Kb {
    /// Ouvre ou crée la base de connaissances au chemin indiqué.
    pub fn open(path: &Path) -> Result<Self> {
        // sqlite-vec est enregistré AVANT l'ouverture : sqlite3_auto_extension
        // s'applique aux connexions ouvertes par la suite, pas à celles déjà
        // en cours.
        ensure_vec_registered();
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            std::fs::create_dir_all(parent).map_err(|e| {
                KbError::Invalid(format!(
                    "création du dossier parent {} impossible : {e}",
                    parent.display()
                ))
            })?;
        }
        let conn = Connection::open(path)?;
        Self::init(conn)
    }

    /// Ouvre une base entièrement en mémoire. Utile pour les tests.
    pub fn open_in_memory() -> Result<Self> {
        ensure_vec_registered();
        let conn = Connection::open_in_memory()?;
        Self::init(conn)
    }

    fn init(conn: Connection) -> Result<Self> {
        // Pragmas sécuritaires et rapides : WAL + synchronous NORMAL donne un
        // bon compromis durabilité/perf pour une base locale. `foreign_keys`
        // pour que ON DELETE CASCADE sur doc_meta fonctionne.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        schema::apply(&conn)?;
        Ok(Self { conn })
    }

    /// Indique si un document identique (même source + même hash) est déjà
    /// présent. Permet aux scanners d'ingestion de distinguer « ajouté »
    /// (nouveau contenu) de « déjà là » (idempotence silencieuse).
    pub fn is_present(&self, source_kind: &str, source_path: &str, hash: &str) -> Result<bool> {
        let n: i64 = self.conn.query_row(
            "SELECT COUNT(*) FROM doc WHERE source_kind=?1 AND source_path=?2 AND content_hash=?3",
            params![source_kind, source_path, hash],
            |r| r.get(0),
        )?;
        Ok(n > 0)
    }

    /// Hash canonique SHA-256 du contenu après normalisation (LF, trim final).
    fn canonical_hash(text: &str) -> (String, String) {
        let normalized = normalize_text(text);
        let mut h = Sha256::new();
        h.update(normalized.as_bytes());
        let digest = h.finalize();
        let hex = digest.iter().fold(String::with_capacity(64), |mut a, b| {
            use std::fmt::Write;
            let _ = write!(a, "{b:02x}");
            a
        });
        (normalized, hex)
    }

    fn now_ms() -> i64 {
        SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    }

    /// Ingère un document. Retourne l'id. Idempotent sur
    /// `(source_kind, source_path, content_hash)`.
    pub fn ingest(&self, doc: Document<'_>) -> Result<i64> {
        if doc.source_kind.trim().is_empty() {
            return Err(KbError::Invalid("source_kind vide".into()));
        }
        if doc.source_path.trim().is_empty() {
            return Err(KbError::Invalid("source_path vide".into()));
        }
        let (content, hash) = Self::canonical_hash(&doc.content);
        let bytes = content.len() as i64;
        let now = Self::now_ms();

        let tx = self.conn.unchecked_transaction()?;

        // Déjà présent à l'identique ? Rien à faire.
        let same: Option<i64> = tx
            .query_row(
                "SELECT id FROM doc WHERE source_kind=?1 AND source_path=?2 AND content_hash=?3",
                params![doc.source_kind, doc.source_path, hash],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(id) = same {
            tx.commit()?;
            return Ok(id);
        }

        // Même source, contenu différent : mise à jour en place.
        let existing: Option<i64> = tx
            .query_row(
                "SELECT id FROM doc WHERE source_kind=?1 AND source_path=?2",
                params![doc.source_kind, doc.source_path],
                |r| r.get(0),
            )
            .optional()?;
        let id = match existing {
            Some(id) => {
                tx.execute(
                    "UPDATE doc SET content_hash=?1, title=?2, content=?3, bytes=?4, updated_at_ms=?5 WHERE id=?6",
                    params![hash, doc.title, content, bytes, now, id],
                )?;
                tx.execute("DELETE FROM doc_meta WHERE doc_id=?1", params![id])?;
                id
            }
            None => {
                tx.execute(
                    "INSERT INTO doc (source_kind, source_path, content_hash, title, content, bytes, created_at_ms, updated_at_ms)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
                    params![doc.source_kind, doc.source_path, hash, doc.title, content, bytes, now],
                )?;
                tx.last_insert_rowid()
            }
        };

        for (k, v) in doc.meta.iter() {
            tx.execute(
                "INSERT INTO doc_meta (doc_id, key, value) VALUES (?1, ?2, ?3)",
                params![id, k, v],
            )?;
        }
        tx.commit()?;
        Ok(id)
    }

    /// Supprime tous les documents correspondant à cette source. Retourne le
    /// nombre de lignes supprimées.
    pub fn forget(&self, source_kind: &str, source_path: &str) -> Result<usize> {
        let n = self.conn.execute(
            "DELETE FROM doc WHERE source_kind=?1 AND source_path=?2",
            params![source_kind, source_path],
        )?;
        Ok(n)
    }

    /// Recherche plein texte (FTS5, BM25 inversé en score). L'extrait est le
    /// contenu autour du premier match (24 mots de contexte, ellipsis `...`).
    pub fn search_fts(&self, query: &str, limit: usize) -> Result<Vec<SearchHit>> {
        if query.trim().is_empty() {
            return Ok(Vec::new());
        }
        let limit = limit.clamp(1, 500) as i64;
        // bm25() renvoie un score où plus bas = plus pertinent. On inverse par
        // 1/(1+bm25) pour exposer un score croissant naturel.
        let mut stmt = self.conn.prepare(
            "SELECT d.id, d.source_kind, d.source_path, d.title,
                    snippet(doc_fts, 1, '', '', '...', 24) AS snip,
                    bm25(doc_fts) AS bm
             FROM doc_fts
             JOIN doc d ON d.id = doc_fts.rowid
             WHERE doc_fts MATCH ?1
             ORDER BY bm
             LIMIT ?2",
        )?;
        let mut hits = Vec::new();
        let mut rows = stmt.query(params![sanitize_fts_query(query), limit])?;
        while let Some(row) = rows.next()? {
            let doc_id: i64 = row.get(0)?;
            let source_kind: String = row.get(1)?;
            let source_path: String = row.get(2)?;
            let title: Option<String> = row.get(3)?;
            let snippet: String = row.get(4)?;
            let bm: f64 = row.get(5)?;
            hits.push(SearchHit {
                doc_id,
                source_kind,
                source_path,
                title,
                snippet,
                score: (1.0 / (1.0 + bm.max(0.0))) as f32,
                meta: self.read_meta(doc_id)?,
            });
        }
        Ok(hits)
    }

    fn read_meta(&self, doc_id: i64) -> Result<Vec<(String, String)>> {
        let mut stmt = self
            .conn
            .prepare("SELECT key, value FROM doc_meta WHERE doc_id=?1 ORDER BY key")?;
        let rows = stmt.query_map(params![doc_id], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(KbError::from)
    }

    /// Associe (ou remplace) l'embedding d'un document. La longueur doit être
    /// exactement `EMBEDDING_DIM`. Les floats sont stockés en blob
    /// little-endian par `sqlite-vec` (format vec0).
    pub fn attach_embedding(&self, doc_id: i64, embedding: &[f32]) -> Result<()> {
        if embedding.len() != EMBEDDING_DIM {
            return Err(KbError::Invalid(format!(
                "embedding de dimension {} attendue, reçu {}",
                EMBEDDING_DIM,
                embedding.len()
            )));
        }
        // Vérifie que le document existe avant de poser l'embedding ; évite
        // des lignes vec orphelines si l'appelant se trompe d'id.
        let exists: Option<i64> = self
            .conn
            .query_row("SELECT id FROM doc WHERE id=?1", params![doc_id], |r| {
                r.get(0)
            })
            .optional()?;
        if exists.is_none() {
            return Err(KbError::Invalid(format!("doc_id {doc_id} inconnu")));
        }
        let blob = f32_slice_as_bytes(embedding);
        // INSERT OR REPLACE : un seul embedding par document.
        self.conn.execute(
            "INSERT OR REPLACE INTO doc_vec(doc_id, embedding) VALUES (?1, ?2)",
            params![doc_id, blob],
        )?;
        Ok(())
    }

    /// Liste les documents dépourvus d'embedding (pour alimentation
    /// différée via Ollama en tranche E). Retourne `(doc_id, content)`,
    /// limitée à `limit` lignes pour l'appel par lot.
    pub fn docs_without_embedding(&self, limit: usize) -> Result<Vec<(i64, String)>> {
        let limit = limit.clamp(1, 1_000) as i64;
        let mut stmt = self.conn.prepare(
            "SELECT d.id, d.content
             FROM doc d
             LEFT JOIN doc_vec v ON v.doc_id = d.id
             WHERE v.doc_id IS NULL
             ORDER BY d.id
             LIMIT ?1",
        )?;
        let rows = stmt.query_map(params![limit], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(KbError::from)
    }

    /// Retire l'embedding d'un document. Idempotent.
    pub fn detach_embedding(&self, doc_id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM doc_vec WHERE doc_id=?1", params![doc_id])?;
        Ok(())
    }

    /// Recherche vectorielle (plus proches voisins par distance cosine).
    /// Score renvoyé = `1.0 - distance`, donc borné entre `-1` et `1`.
    pub fn search_vec(&self, embedding: &[f32], limit: usize) -> Result<Vec<SearchHit>> {
        if embedding.len() != EMBEDDING_DIM {
            return Err(KbError::Invalid(format!(
                "embedding de dimension {} attendue, reçu {}",
                EMBEDDING_DIM,
                embedding.len()
            )));
        }
        let limit = limit.clamp(1, 500) as i64;
        let blob = f32_slice_as_bytes(embedding);
        let mut stmt = self.conn.prepare(
            "SELECT d.id, d.source_kind, d.source_path, d.title,
                    substr(d.content, 1, 240) AS snip,
                    v.distance
             FROM doc_vec v
             JOIN doc d ON d.id = v.doc_id
             WHERE v.embedding MATCH ?1 AND k = ?2
             ORDER BY v.distance",
        )?;
        let mut hits = Vec::new();
        let mut rows = stmt.query(params![blob, limit])?;
        while let Some(row) = rows.next()? {
            let doc_id: i64 = row.get(0)?;
            let source_kind: String = row.get(1)?;
            let source_path: String = row.get(2)?;
            let title: Option<String> = row.get(3)?;
            let snippet: String = row.get(4)?;
            let distance: f64 = row.get(5)?;
            hits.push(SearchHit {
                doc_id,
                source_kind,
                source_path,
                title,
                snippet,
                score: (1.0 - distance) as f32,
                meta: self.read_meta(doc_id)?,
            });
        }
        Ok(hits)
    }

    /// Recherche hybride : exécute FTS5 et (si `embedding` est fourni) la
    /// recherche vectorielle, puis fusionne les deux rangs par Reciprocal
    /// Rank Fusion (`k=60`). Retourne les `limit` meilleurs documents, score
    /// = somme des `1/(k+rank)` de chaque composante où le document apparaît.
    pub fn search_hybrid(
        &self,
        query: &str,
        embedding: Option<&[f32]>,
        limit: usize,
    ) -> Result<Vec<SearchHit>> {
        let limit = limit.clamp(1, 500);
        let per_side = (limit * 3).clamp(limit, 300);
        let fts_hits = self.search_fts(query, per_side).unwrap_or_default();
        let vec_hits = match embedding {
            Some(v) => self.search_vec(v, per_side).unwrap_or_default(),
            None => Vec::new(),
        };
        const RRF_K: f32 = 60.0;
        let mut acc: std::collections::HashMap<i64, (SearchHit, f32)> =
            std::collections::HashMap::new();
        let mut fuse = |rank: usize, hit: SearchHit| {
            let r = rank as f32;
            let contrib = 1.0 / (RRF_K + r);
            match acc.get_mut(&hit.doc_id) {
                Some((_h, s)) => *s += contrib,
                None => {
                    let doc_id = hit.doc_id;
                    acc.insert(doc_id, (hit, contrib));
                }
            }
        };
        for (i, h) in fts_hits.into_iter().enumerate() {
            fuse(i + 1, h);
        }
        for (i, h) in vec_hits.into_iter().enumerate() {
            fuse(i + 1, h);
        }
        let mut ranked: Vec<(SearchHit, f32)> = acc.into_values().collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        Ok(ranked
            .into_iter()
            .take(limit)
            .map(|(mut h, s)| {
                h.score = s;
                h
            })
            .collect())
    }

    /// Métadonnées (`doc_meta`) de tous les documents d'un `source_kind`,
    /// triées par `source_path` puis par clé. Sert notamment à relire les
    /// fiches `dependency` (front-matter 14 champs) sans parser le YAML.
    pub fn meta_by_source_kind(&self, source_kind: &str) -> Result<Vec<DocMeta>> {
        let mut stmt = self.conn.prepare(
            "SELECT d.source_path, m.key, m.value
               FROM doc d LEFT JOIN doc_meta m ON m.doc_id = d.id
              WHERE d.source_kind = ?1
              ORDER BY d.source_path, m.key",
        )?;
        let rows = stmt.query_map(params![source_kind], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, Option<String>>(2)?,
            ))
        })?;
        let mut out: Vec<DocMeta> = Vec::new();
        for row in rows {
            let (path, key, value) = row?;
            if out.last().is_none_or(|d| d.source_path != path) {
                out.push(DocMeta {
                    source_path: path,
                    meta: Vec::new(),
                });
            }
            if let (Some(k), Some(v)) = (key, value) {
                out.last_mut().unwrap().meta.push((k, v));
            }
        }
        Ok(out)
    }

    pub fn stats(&self) -> Result<KbStats> {
        let documents: i64 = self
            .conn
            .query_row("SELECT COUNT(*) FROM doc", [], |r| r.get(0))?;
        let bytes_total: i64 =
            self.conn
                .query_row("SELECT COALESCE(SUM(bytes),0) FROM doc", [], |r| r.get(0))?;
        let mut stmt = self.conn.prepare(
            "SELECT source_kind, COUNT(*) FROM doc GROUP BY source_kind ORDER BY source_kind",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
        let by_source_kind = rows
            .map(|r| r.map(|(k, n)| (k, n as u64)))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        Ok(KbStats {
            documents: documents as u64,
            bytes_total: bytes_total as u64,
            by_source_kind,
        })
    }
}

/// Accès publique à la normalisation + hash, utilisé par les scanners pour
/// éviter d'ingérer un fichier inchangé.
pub(crate) fn canonical_hash_public(text: &str) -> (String, String) {
    Kb::canonical_hash(text)
}

/// Vue `&[u8]` d'un slice de `f32` en little-endian. `sqlite-vec` attend ce
/// format pour sa vtable vec0. `zerocopy` fournit la conversion sans unsafe
/// et sans copie (le slice source doit déjà être aligné, ce que `Vec<f32>` et
/// `&[f32]` garantissent).
fn f32_slice_as_bytes(v: &[f32]) -> &[u8] {
    use zerocopy::IntoBytes;
    v.as_bytes()
}

/// Normalise un texte pour l'ingestion : CRLF → LF, retire le BOM UTF-8
/// éventuel, pas de trim global (on garde la structure interne).
fn normalize_text(text: &str) -> String {
    let stripped = text.strip_prefix('\u{feff}').unwrap_or(text);
    stripped.replace("\r\n", "\n").replace('\r', "\n")
}

/// Échappe les caractères qui ont une signification spéciale en FTS5 (`"` et
/// les opérateurs). Stratégie minimale : si la requête contient un guillemet,
/// on la laisse telle quelle (l'utilisateur sait ce qu'il fait) ; sinon on la
/// place entre guillemets pour forcer un match phrase sécurisé. Les tokens
/// réservés restent utilisables entre guillemets.
fn sanitize_fts_query(q: &str) -> String {
    let q = q.trim();
    if q.contains('"') {
        q.to_string()
    } else {
        // Encapsule chaque terme pour éviter l'interprétation des `-`, `*`, `:`.
        let terms: Vec<String> = q
            .split_whitespace()
            .map(|t| format!("\"{}\"", t.replace('"', "")))
            .collect();
        terms.join(" ")
    }
}
