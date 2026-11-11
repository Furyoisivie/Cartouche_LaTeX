// SPDX-License-Identifier: GPL-3.0-or-later
//! Schéma des réglages (section 3.6) : défauts, bornes, préréglages
//! Portable / Bureau, clés autorisées au niveau projet, validation.

use serde_json::{Map, Value, json};

use crate::ipc::types::PerformancePreset;

#[derive(Debug, Clone)]
pub enum Kind {
    Bool,
    Enum(&'static [&'static str]),
    /// Entier borné (inclus).
    Int(i64, i64),
    /// Réel borné (inclus) ; `step` optionnel.
    Float(f64, f64, Option<f64>),
    String,
    /// Chaîne ou null.
    OptString,
    /// Réel borné ou null.
    OptFloat(f64, f64, Option<f64>),
    /// Recette (`RecipeId`).
    Recipe,
    StringArray,
    /// Liste de `TerminalProfileConfig`.
    Profiles,
    /// Liste de `provider::ProviderConfig` (fournisseurs d'IA distants). Les clés
    /// API ne figurent jamais ici : elles vivent dans le trousseau de l'OS.
    Providers,
    /// Dossier de sortie relatif, sans `..`.
    OutDir,
    /// Durée au format Ollama (`10m`, `1h`, `-1`, `300`).
    KeepAlive,
    /// Nom de modèle Ollama ou null (voir `valid_model_name`).
    OptModel,
}

pub struct Key {
    pub name: &'static str,
    pub kind: Kind,
    /// Défaut pour le préréglage Portable.
    pub portable: fn() -> Value,
    /// Défaut pour le préréglage Bureau (`None` = identique).
    pub desktop: Option<fn() -> Value>,
}

macro_rules! k {
    ($name:literal, $kind:expr, $def:expr) => {
        Key {
            name: $name,
            kind: $kind,
            portable: || json!($def),
            desktop: None,
        }
    };
    ($name:literal, $kind:expr, P $p:expr, B $b:expr) => {
        Key {
            name: $name,
            kind: $kind,
            portable: || json!($p),
            desktop: Some(|| json!($b)),
        }
    };
}

pub const DEFAULT_FILES_EXCLUDE: &[&str] = &[
    ".build/**",
    "**/*.aux",
    "**/*.log",
    "**/*.fls",
    "**/*.fdb_latexmk",
    "**/*.synctex.gz",
    "**/*.out",
    "**/*.toc",
    "**/*.bbl",
    "**/*.blg",
    "**/*.bcf",
    "**/*.run.xml",
    ".git/**",
    ".cartouche/**",
];

pub fn keys() -> &'static [Key] {
    use Kind::*;
    static KEYS: std::sync::OnceLock<Vec<Key>> = std::sync::OnceLock::new();
    KEYS.get_or_init(|| {
        vec![
            k!(
                "appearance.theme",
                Enum(&["system", "light", "dark"]),
                "system"
            ),
            k!(
                "appearance.density",
                Enum(&["compact", "comfort"]),
                "compact"
            ),
            k!(
                "appearance.uiScale",
                OptFloat(0.9, 2.0, Some(0.1)),
                Value::Null
            ),
            k!(
                "appearance.reduceMotion",
                Enum(&["system", "on", "off"]),
                "system"
            ),
            k!("window.nativeTitleBar", Bool, false),
            k!("editor.fontFamily", String, "IBM Plex Mono"),
            k!("editor.fontSize", Int(8, 32), 13),
            k!("editor.lineHeight", Float(1.0, 2.5, None), 1.54),
            k!("editor.tabSize", Int(1, 8), 2),
            k!("editor.insertSpaces", Bool, true),
            k!("editor.wordWrap", Bool, true),
            k!("editor.ligatures", Bool, false),
            k!(
                "editor.autoSave",
                Enum(&["off", "onFocusChange", "afterDelay"]),
                "off"
            ),
            k!("editor.autoSaveDelayMs", Int(200, 10_000), 1000),
            k!("editor.newFileEol", Enum(&["lf", "crlf"]), "lf"),
            k!(
                "editor.newFileEncoding",
                Enum(&["utf-8", "utf-8-bom"]),
                "utf-8"
            ),
            k!("editor.trimTrailingWhitespace", Bool, false),
            k!("compile.recipe", Recipe, "latexmkPdf"),
            k!(
                "compile.autoMode",
                Enum(&["onSave", "idle", "off"]),
                "onSave"
            ),
            k!("compile.debounceMs", Int(400, 3000), 900),
            k!("compile.externalQuietMs", Int(300, 5000), 1000),
            k!("compile.outDir", OutDir, ".build"),
            k!("compile.copyPdfToRootDir", Bool, true),
            k!(
                "compile.revealProblems",
                Enum(&["always", "never", "ifClosed"]),
                "ifClosed"
            ),
            k!("compile.shellEscape", Bool, false),
            k!("compile.saveAllBeforeBuild", Bool, true),
            k!("compile.stallTimeoutMs", Int(10_000, 300_000), 30_000),
            k!("compile.compileOnOpen", Bool, P false, B true),
            k!(
                "compile.extraArgs",
                StringArray,
                Vec::<std::string::String>::new()
            ),
            k!(
                "tex.distribution",
                Enum(&["auto", "texlive", "miktex", "tectonic"]),
                "auto"
            ),
            k!("tex.binDir", OptString, Value::Null),
            k!("tex.perlPath", OptString, Value::Null),
            k!("tex.miktexEnableInstaller", Bool, false),
            k!("pdf.rulers", Bool, true),
            k!("pdf.followCursor", Bool, false),
            k!(
                "pdf.inverseTrigger",
                Enum(&["ctrlClick", "doubleClick"]),
                "ctrlClick"
            ),
            k!(
                "pdf.defaultFit",
                Enum(&["textWidth", "pageWidth", "page"]),
                "textWidth"
            ),
            k!(
                "pdf.scrollMode",
                Enum(&["continuous", "page"]),
                "continuous"
            ),
            k!("pdf.bitmapCachePages", Int(2, 60), P 6, B 20),
            k!("pdf.maxDevicePixelRatio", Float(1.0, 4.0, None), P 1.5, B 3),
            k!("synctex.backend", Enum(&["auto", "native", "cli"]), "auto"),
            k!("synctex.markerMs", Int(300, 5000), 1200),
            k!("terminal.defaultProfile", String, "powershell"),
            k!("terminal.fontFamily", OptString, Value::Null),
            k!("terminal.fontSize", Int(8, 32), 13),
            k!("terminal.scrollback", Int(500, 100_000), P 5000, B 10_000),
            k!("terminal.webgl", Enum(&["auto", "on", "off"]), "auto"),
            k!("terminal.confirmMultilinePaste", Bool, true),
            k!(
                "terminal.profiles",
                Profiles,
                Vec::<std::string::String>::new()
            ),
            k!("ai.enabled", Bool, true),
            k!("ai.ollamaHost", String, "http://127.0.0.1:11434"),
            k!("ai.chatModel", OptModel, Value::Null),
            k!("ai.numCtx", Int(2048, 262_144), P 16384, B 32768),
            k!("ai.temperature", Float(0.0, 2.0, None), 0.3),
            k!("ai.keepAlive", KeepAlive, "10m"),
            k!("ai.errorContextLines", Int(0, 50), 10),
            k!("ai.fim.enabled", Bool, false),
            k!("ai.fim.model", OptModel, Value::Null),
            k!(
                "ai.providers",
                Providers,
                Vec::<crate::provider::ProviderConfig>::new()
            ),
            k!(
                "layout.preset",
                Enum(&["writing", "debug", "agent", "review"]),
                "writing"
            ),
            k!(
                "layout.assistantMode",
                Enum(&["auto", "column", "tab", "hidden"]),
                "auto"
            ),
            k!(
                "keyboard.profile",
                Enum(&["texstudio", "vscode"]),
                "texstudio"
            ),
            k!(
                "keyboard.layout",
                Enum(&["auto", "azertyFr", "qwertyUs"]),
                "auto"
            ),
            k!("keyboard.keepTexstudioFormatting", Bool, true),
            k!(
                "performance.preset",
                Enum(&["portable", "desktop"]),
                "portable"
            ),
            k!("project.rootFollowsActive", Bool, false),
            k!("files.exclude", StringArray, DEFAULT_FILES_EXCLUDE),
            k!("onboarding.completed", Bool, false),
            k!("dev.showMetrics", Bool, false),
        ]
    })
}

pub fn key(name: &str) -> Option<&'static Key> {
    keys().iter().find(|k| k.name == name)
}

/// Clés autorisées au niveau projet (3.6).
pub fn allowed_in_project(name: &str) -> bool {
    name.starts_with("compile.")
        || matches!(
            name,
            "tex.distribution"
                | "editor.tabSize"
                | "editor.insertSpaces"
                | "editor.newFileEol"
                | "editor.newFileEncoding"
                | "editor.trimTrailingWhitespace"
                | "synctex.backend"
                | "pdf.followCursor"
                | "ai.chatModel"
                | "ai.numCtx"
                | "files.exclude"
        )
}

/// Clés de projet capables de faire exécuter des commandes (options de latexmk ou des moteurs,
/// shell-escape, compilation sans action de l'utilisateur). Elles ne s'appliquent que si le dossier
/// est approuvé (`trust = trusted`, PRJ-06) ; sinon elles sont ignorées et motivent le bandeau.
pub const PROJECT_SENSITIVE: &[&str] = &[
    "compile.extraArgs",
    "compile.shellEscape",
    "compile.compileOnOpen",
];

pub fn sensitive_in_project(name: &str) -> bool {
    PROJECT_SENSITIVE.contains(&name)
}

/// Nom de modèle Ollama (`qwen3.5:4b`, `hf.co/org/modele:Q4_K_M`) : il est inséré dans les
/// commandes des sous-menus du profil Ollama, d'où un jeu de caractères restreint.
pub fn valid_model_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && !s.starts_with('-')
        && s.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '-' | '+' | '@')
        })
}

/// Clés dont le défaut dépend du préréglage.
pub fn preset_keys() -> impl Iterator<Item = &'static Key> {
    keys().iter().filter(|k| k.desktop.is_some())
}

/// Défauts pour un préréglage donné (`performance.preset` compris).
pub fn defaults_for(preset: PerformancePreset) -> Map<String, Value> {
    let mut m = Map::new();
    for k in keys() {
        let v = match (preset, k.desktop) {
            (PerformancePreset::Desktop, Some(d)) => d(),
            _ => (k.portable)(),
        };
        m.insert(k.name.to_string(), v);
    }
    m.insert(
        "performance.preset".into(),
        json!(match preset {
            PerformancePreset::Desktop => "desktop",
            PerformancePreset::Portable => "portable",
        }),
    );
    m
}

fn check_step(v: f64, min: f64, step: Option<f64>) -> bool {
    match step {
        None => true,
        Some(s) => {
            let n = (v - min) / s;
            (n - n.round()).abs() < 1e-6
        }
    }
}

fn valid_keep_alive(s: &str) -> bool {
    let s = s.trim();
    if s.is_empty() {
        return false;
    }
    if s.parse::<i64>().is_ok() {
        return true;
    }
    // Durée Go : suite de <nombre><unité> (ms, s, m, h).
    let re = regex::Regex::new(r"^-?(\d+(\.\d+)?(ms|s|m|h))+$").unwrap();
    re.is_match(s)
}

/// Valide une valeur pour une clé. Renvoie un message d'erreur en français.
pub fn validate(name: &str, v: &Value) -> Result<(), String> {
    let Some(k) = key(name) else {
        return Err(format!("Réglage inconnu : {name}."));
    };
    let bad = |what: &str| Err(format!("Valeur invalide pour {name} : {what}."));
    match &k.kind {
        Kind::Bool => {
            if !v.is_boolean() {
                return bad("booléen attendu");
            }
        }
        Kind::Enum(vals) => match v.as_str() {
            Some(s) if vals.contains(&s) => {}
            _ => return bad(&format!("une valeur parmi {}", vals.join(", "))),
        },
        Kind::Int(min, max) => match v
            .as_i64()
            .or_else(|| v.as_f64().filter(|f| f.fract() == 0.0).map(|f| f as i64))
        {
            Some(i) if i >= *min && i <= *max => {}
            _ => return bad(&format!("entier entre {min} et {max}")),
        },
        Kind::Float(min, max, step) => match v.as_f64() {
            Some(f) if f >= *min && f <= *max && check_step(f, *min, *step) => {}
            _ => return bad(&format!("nombre entre {min} et {max}")),
        },
        Kind::OptFloat(min, max, step) => {
            if !v.is_null() {
                match v.as_f64() {
                    Some(f)
                        if f >= *min - 1e-9 && f <= *max + 1e-9 && check_step(f, *min, *step) => {}
                    _ => return bad(&format!("null ou nombre entre {min} et {max}")),
                }
            }
        }
        Kind::String => {
            if !v.is_string() {
                return bad("texte attendu");
            }
            if name == "ai.ollamaHost" {
                let s = v.as_str().unwrap();
                if !(s.starts_with("http://") || s.starts_with("https://")) {
                    return bad("URL http(s) attendue");
                }
            }
        }
        Kind::OptString => {
            if !(v.is_null() || v.is_string()) {
                return bad("texte ou null attendu");
            }
        }
        Kind::Recipe => {
            if v.as_str()
                .and_then(crate::ipc::types::RecipeId::parse)
                .is_none()
            {
                return bad("recette inconnue");
            }
        }
        Kind::StringArray => {
            if !v
                .as_array()
                .is_some_and(|a| a.iter().all(|x| x.is_string()))
            {
                return bad("liste de textes attendue");
            }
            if name == "files.exclude" {
                for g in v.as_array().unwrap() {
                    if globset::Glob::new(g.as_str().unwrap()).is_err() {
                        return bad(&format!("motif invalide « {} »", g.as_str().unwrap()));
                    }
                }
            }
        }
        Kind::Profiles => {
            if serde_json::from_value::<Vec<crate::ipc::types::TerminalProfileConfig>>(v.clone())
                .is_err()
            {
                return bad("liste de profils de terminal attendue");
            }
        }
        Kind::Providers => {
            if serde_json::from_value::<Vec<crate::provider::ProviderConfig>>(v.clone()).is_err() {
                return bad("liste de fournisseurs d'IA attendue");
            }
        }
        Kind::OutDir => match v.as_str() {
            Some(s)
                if !s.is_empty()
                    && !s.starts_with('-')
                    && !s.split(['/', '\\']).any(|p| p == "..")
                    && !std::path::Path::new(s).is_absolute()
                    && !s.contains(':') => {}
            _ => return bad("dossier relatif sans « .. »"),
        },
        Kind::OptModel => match v {
            Value::Null => {}
            Value::String(s) if valid_model_name(s) => {}
            _ => return bad("nom de modèle Ollama (lettres, chiffres, . _ : / - + @)"),
        },
        Kind::KeepAlive => match v.as_str() {
            Some(s) if valid_keep_alive(s) => {}
            _ => return bad("durée Ollama (ex. 10m, 1h, -1)"),
        },
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_defaults_valid() {
        for p in [PerformancePreset::Portable, PerformancePreset::Desktop] {
            for (k, v) in defaults_for(p) {
                validate(&k, &v).unwrap_or_else(|e| panic!("{k} : {e}"));
            }
        }
        assert_eq!(keys().len(), 69);
    }

    #[test]
    fn preset_values() {
        let p = defaults_for(PerformancePreset::Portable);
        let b = defaults_for(PerformancePreset::Desktop);
        assert_eq!(p["ai.numCtx"], 16384);
        assert_eq!(b["ai.numCtx"], 32768);
        assert_eq!(p["pdf.bitmapCachePages"], 6);
        assert_eq!(b["compile.compileOnOpen"], true);
        assert_eq!(preset_keys().count(), 5);
    }

    #[test]
    fn bounds() {
        assert!(validate("editor.fontSize", &json!(7)).is_err());
        assert!(validate("editor.fontSize", &json!(32)).is_ok());
        assert!(validate("appearance.uiScale", &json!(1.25)).is_err());
        assert!(validate("appearance.uiScale", &json!(1.3)).is_ok());
        assert!(validate("appearance.uiScale", &Value::Null).is_ok());
        assert!(validate("compile.outDir", &json!("../out")).is_err());
        assert!(validate("compile.recipe", &json!("foo")).is_err());
        assert!(validate("ai.keepAlive", &json!("1h30m")).is_ok());
        assert!(validate("ai.keepAlive", &json!("demain")).is_err());
        assert!(validate("files.exclude", &json!(["[z-a"])).is_err());
        assert!(
            validate(
                "terminal.profiles",
                &json!([{ "id": "x", "label": "X", "command": "bash" }])
            )
            .is_ok()
        );
        assert!(validate("nope.key", &json!(1)).is_err());
    }
}
