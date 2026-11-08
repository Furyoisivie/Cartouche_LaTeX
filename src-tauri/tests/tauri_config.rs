// SPDX-License-Identifier: GPL-3.0-or-later
//! Garde-fous de configuration découverts à l'intégration (application réelle sous WebKitGTK).

use serde_json::Value;

fn conf() -> Value {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

/// CodeMirror (style-mod) injecte ses styles dans un `<style>` à l'exécution. Si Tauri ajoute un nonce
/// ou des empreintes à `style-src`, `'unsafe-inline'` est ignoré par le navigateur : l'éditeur perd sa
/// mise en page (texte hors de la vue). `style-src` doit donc être exclu de la modification de CSP.
#[test]
fn style_src_is_not_modified_by_tauri() {
    let c = conf();
    let sec = &c["app"]["security"];
    assert!(
        sec["csp"]
            .as_str()
            .unwrap()
            .contains("style-src 'self' 'unsafe-inline'")
    );
    let d = &sec["dangerousDisableAssetCspModification"];
    let ok = d == &Value::Bool(true)
        || d.as_array()
            .is_some_and(|a| a.iter().any(|v| v == "style-src"));
    assert!(
        ok,
        "dangerousDisableAssetCspModification doit contenir \"style-src\""
    );
    // Les scripts restent protégés par les empreintes de Tauri.
    assert!(
        d.as_array()
            .is_some_and(|a| !a.iter().any(|v| v == "script-src"))
    );
}

/// `freezePrototype` est conservé (sécurité) ; la compatibilité de xterm.js est assurée au build
/// (scripts/freeze-prototype-compat.mjs, contrôlé par scripts/check-bundle.mjs).
#[test]
fn freeze_prototype_kept() {
    assert_eq!(
        conf()["app"]["security"]["freezePrototype"],
        Value::Bool(true)
    );
}

/// Snap Layouts : le plugin n'est enregistré que sous Windows, ses permissions sont dans une capacité
/// limitée à Windows (sinon la construction échoue ailleurs sur une permission inconnue).
#[test]
fn snap_layout_capability_windows_only() {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/capabilities/windows.json");
    let c: Value = serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap();
    assert_eq!(c["platforms"], serde_json::json!(["windows"]));
    assert!(
        c["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "snap-layout:default")
    );
}
