// SPDX-License-Identifier: GPL-3.0-or-later
//! Compilation : recettes, exécuteur, orchestrateur direct, service, cache PDF.

pub mod diagnostics;
pub mod direct;
pub mod pdf_cache;
pub mod protocol;
pub mod recipes;
pub mod runner;
pub mod service;
pub mod stall;

#[cfg(test)]
mod tests;
