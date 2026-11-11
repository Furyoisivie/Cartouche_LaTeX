-- SPDX-License-Identifier: GPL-3.0-or-later
-- Migration 0002 : recherche vectorielle (sqlite-vec, tranche B).
-- Dimension fixée à 768 pour nomic-embed-text. Changer de modèle demandera
-- une migration qui recrée doc_vec sous un nom distinct.

CREATE VIRTUAL TABLE IF NOT EXISTS doc_vec USING vec0(
  doc_id   INTEGER PRIMARY KEY,
  embedding FLOAT[768]
);
