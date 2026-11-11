// SPDX-License-Identifier: GPL-3.0-or-later
//! Migration unique du schéma SQLite. La table `schema_version` autorise
//! des migrations additives sans effort en tranche B (ajout de doc_vec).

use rusqlite::{Connection, params};

use crate::Result;

const CURRENT_VERSION: i64 = 2;

pub fn apply(conn: &Connection) -> Result<()> {
    conn.execute(
        "CREATE TABLE IF NOT EXISTS schema_version (
            version   INTEGER NOT NULL,
            applied_at INTEGER NOT NULL
        )",
        [],
    )?;
    let current: Option<i64> = conn
        .query_row(
            "SELECT MAX(version) FROM schema_version",
            [],
            |r| r.get::<_, Option<i64>>(0),
        )
        .unwrap_or(None);
    let current = current.unwrap_or(0);

    let now = || {
        std::time::SystemTime::now()
            .duration_since(std::time::SystemTime::UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0)
    };

    if current < 1 {
        conn.execute_batch(include_str!("migrations/0001_init.sql"))?;
        conn.execute(
            "INSERT INTO schema_version (version, applied_at) VALUES (?1, ?2)",
            params![1, now()],
        )?;
    }
    if current < 2 {
        conn.execute_batch(include_str!("migrations/0002_vec.sql"))?;
        conn.execute(
            "INSERT INTO schema_version (version, applied_at) VALUES (?1, ?2)",
            params![2, now()],
        )?;
    }

    // Garde-fou : la version courante ne doit pas dépasser CURRENT_VERSION (base
    // ouverte par une version ultérieure du binaire).
    let after: i64 = conn.query_row("SELECT MAX(version) FROM schema_version", [], |r| r.get(0))?;
    if after > CURRENT_VERSION {
        return Err(crate::KbError::Invalid(format!(
            "la base est en schéma {after}, ce binaire ne gère que {CURRENT_VERSION}"
        )));
    }
    Ok(())
}
