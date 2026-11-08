// SPDX-License-Identifier: GPL-3.0-or-later
//! Test de contrat (7.4) : exemples sérialisés dans `target/ipc-examples/`,
//! 65 commandes et 21 événements, cohérence avec `src/ipc/*.ts` quand Track B
//! les a publiés (lecture seule).

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use cartouche_lib::ipc::{self, examples};

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

#[test]
fn writes_examples() {
    let out = repo().join("target").join("ipc-examples");
    std::fs::create_dir_all(&out).unwrap();
    let ex = examples::examples();
    let mut names = BTreeSet::new();
    for (name, v) in &ex {
        assert!(names.insert(*name), "exemple en double : {name}");
        let file = out.join(format!("{}.json", name.replace('#', "__")));
        std::fs::write(&file, serde_json::to_string_pretty(v).unwrap()).unwrap();
    }
    // Chaque événement a un exemple de sa charge utile.
    for (ev, ty) in examples::EVENT_PAYLOADS {
        assert!(ipc::events::ALL.contains(&ev));
        assert!(names.contains(ty), "pas d'exemple pour {ty} ({ev})");
    }
    // Index pour le test TS.
    let index: BTreeMap<&str, String> = ex
        .iter()
        .map(|(n, _)| (*n, format!("{}.json", n.replace('#', "__"))))
        .collect();
    std::fs::write(out.join("index.json"), serde_json::to_string_pretty(&serde_json::json!({ "examples": index, "commands": ipc::COMMANDS, "events": ipc::events::ALL, "eventPayloads": examples::EVENT_PAYLOADS.iter().map(|(e, t)| (e.to_string(), t.to_string())).collect::<BTreeMap<_, _>>() })).unwrap()).unwrap();
}

#[test]
fn null_fields_are_present() {
    // Règle 3.4.1 point 5 : un `T | null` de réponse est toujours présent.
    for (name, v) in examples::examples() {
        fn walk(v: &serde_json::Value, path: &str, name: &str) {
            match v {
                serde_json::Value::Object(m) => {
                    for (k, x) in m {
                        assert!(
                            !k.contains('_') || k.starts_with('$') || k.contains('.'),
                            "{name}: clé non camelCase {path}.{k}"
                        );
                        walk(x, &format!("{path}.{k}"), name);
                    }
                }
                serde_json::Value::Array(a) => a.iter().for_each(|x| walk(x, path, name)),
                _ => {}
            }
        }
        walk(&v, "", name);
    }
    let pdf = examples::examples()
        .into_iter()
        .find(|(n, _)| *n == "SyncInverseResult")
        .unwrap()
        .1;
    assert!(pdf.as_object().unwrap().contains_key("column"));
    assert!(pdf["file"].as_object().unwrap().contains_key("rel"));
}

#[test]
fn commands_and_events_count() {
    assert_eq!(ipc::COMMANDS.len(), 65);
    assert_eq!(ipc::events::ALL.len(), 21);
}

fn ts_string_list(src: &str, marker: &str) -> Option<Vec<String>> {
    let start = src.find(marker)?;
    let rest = &src[start..];
    let open = rest.find("= [").map(|i| i + 2).or_else(|| rest.find('['))?;
    let close = rest[open..].find(']')? + open;
    let body = &rest[open + 1..close];
    let re = regex::Regex::new(r"'([^']+)'").unwrap();
    Some(re.captures_iter(body).map(|c| c[1].to_string()).collect())
}

#[test]
fn matches_frontend_lists_when_present() {
    let cmds = repo().join("src/ipc/commands.ts");
    let evs = repo().join("src/ipc/events.ts");
    if let Ok(src) = std::fs::read_to_string(&cmds) {
        let ts = ts_string_list(&src, "COMMAND_NAMES").expect("COMMAND_NAMES introuvable");
        assert_eq!(
            ts,
            ipc::COMMANDS
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
            "COMMAND_NAMES diffère de ipc::COMMANDS"
        );
    }
    if let Ok(src) = std::fs::read_to_string(&evs) {
        let ts = ts_string_list(&src, "EVENT_NAMES").expect("EVENT_NAMES introuvable");
        assert_eq!(
            ts,
            ipc::events::ALL
                .iter()
                .map(|s| s.to_string())
                .collect::<Vec<_>>(),
            "EVENT_NAMES diffère de events::ALL"
        );
    }
}

#[test]
fn settings_keys_match_types_ts() {
    let Ok(src) = std::fs::read_to_string(repo().join("src/ipc/types.ts")) else {
        return;
    };
    let start = src.find("export interface Settings {").unwrap();
    let end = start + src[start..].find("\n}").unwrap();
    let re = regex::Regex::new(r"'([a-zA-Z.]+)':").unwrap();
    let ts: BTreeSet<String> = re
        .captures_iter(&src[start..end])
        .map(|c| c[1].to_string())
        .collect();
    let rs: BTreeSet<String> = cartouche_lib::settings::schema::keys()
        .iter()
        .map(|k| k.name.to_string())
        .collect();
    assert_eq!(ts, rs);
}
