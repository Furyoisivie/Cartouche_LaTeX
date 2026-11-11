-- SPDX-License-Identifier: GPL-3.0-or-later
-- Migration 0001 : schéma initial de la base de connaissances.
-- FTS5 inclus (rusqlite bundled). doc_vec arrive en tranche B (sqlite-vec).

CREATE TABLE IF NOT EXISTS doc (
  id             INTEGER PRIMARY KEY,
  source_kind    TEXT    NOT NULL,
  source_path    TEXT    NOT NULL,
  content_hash   TEXT    NOT NULL,
  title          TEXT,
  content        TEXT    NOT NULL,
  bytes          INTEGER NOT NULL,
  created_at_ms  INTEGER NOT NULL,
  updated_at_ms  INTEGER NOT NULL,
  UNIQUE(source_kind, source_path, content_hash)
);

CREATE INDEX IF NOT EXISTS doc_source_idx ON doc(source_kind, source_path);

CREATE TABLE IF NOT EXISTS doc_meta (
  doc_id  INTEGER NOT NULL REFERENCES doc(id) ON DELETE CASCADE,
  key     TEXT    NOT NULL,
  value   TEXT    NOT NULL,
  PRIMARY KEY (doc_id, key)
);

CREATE INDEX IF NOT EXISTS doc_meta_key_value_idx ON doc_meta(key, value);

-- FTS5 avec contenu source doc.id, mis à jour via triggers.
CREATE VIRTUAL TABLE IF NOT EXISTS doc_fts USING fts5(
  title, content,
  content='doc', content_rowid='id',
  tokenize='unicode61 remove_diacritics 2'
);

-- Triggers de synchronisation doc -> doc_fts.
CREATE TRIGGER IF NOT EXISTS doc_ai AFTER INSERT ON doc BEGIN
  INSERT INTO doc_fts(rowid, title, content) VALUES (new.id, new.title, new.content);
END;
CREATE TRIGGER IF NOT EXISTS doc_ad AFTER DELETE ON doc BEGIN
  INSERT INTO doc_fts(doc_fts, rowid, title, content) VALUES ('delete', old.id, old.title, old.content);
END;
CREATE TRIGGER IF NOT EXISTS doc_au AFTER UPDATE ON doc BEGIN
  INSERT INTO doc_fts(doc_fts, rowid, title, content) VALUES ('delete', old.id, old.title, old.content);
  INSERT INTO doc_fts(rowid, title, content) VALUES (new.id, new.title, new.content);
END;

CREATE TABLE IF NOT EXISTS ingestion_log (
  id             INTEGER PRIMARY KEY,
  started_at_ms  INTEGER NOT NULL,
  finished_at_ms INTEGER,
  source_kind    TEXT    NOT NULL,
  source_root    TEXT    NOT NULL,
  added          INTEGER NOT NULL DEFAULT 0,
  updated        INTEGER NOT NULL DEFAULT 0,
  skipped_same   INTEGER NOT NULL DEFAULT 0,
  errors         INTEGER NOT NULL DEFAULT 0,
  notes          TEXT
);
