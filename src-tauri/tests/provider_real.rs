// SPDX-License-Identifier: GPL-3.0-or-later
//! Validation Palier 1 sur machine réelle (P1-1 à P1-5 du rapport
//! `docs/audit/palier1_p1_validation.md`). Tests `#[ignore]` : lancés avec
//! `cargo test --test provider_real -- --ignored`. Prérequis listés par test ;
//! un prérequis manquant fait sortir le test en `return` sans échec.
//!
//! Aucune clé API n'est jamais écrite dans un journal ni dans un message
//! d'erreur. Les clés fournies via `OPENAI_API_KEY` et `ANTHROPIC_API_KEY`
//! restent dans `std::env` du processus de test et dans le trousseau de l'OS
//! pour les scénarios qui testent explicitement `KeyringStore`.

use std::process::Command;
use std::sync::Arc;
use std::time::Duration;

use cartouche_lib::ipc::types::{
    ChatMessage, ChatOptions, ChatRole, ChatStartReq, ChatStreamEvent, ProviderUpsertReq,
};
use cartouche_lib::ollama::ChatSink;
use cartouche_lib::provider::{ProviderKind, ProviderManager};
use cartouche_lib::secrets::{KeyringStore, SecretStore};
use parking_lot::Mutex;
use tokio::runtime::Handle;
use tokio::time::timeout;

#[derive(Default)]
struct Sink(Mutex<Vec<ChatStreamEvent>>);
impl ChatSink for Sink {
    fn send(&self, ev: ChatStreamEvent) {
        self.0.lock().push(ev);
    }
}

/// Collecte les deltas texte et renvoie `(texte, termine_proprement)`.
fn drain(sink: &Sink) -> (String, bool) {
    let evs = sink.0.lock();
    let mut text = String::new();
    let mut done = false;
    for ev in evs.iter() {
        match ev {
            ChatStreamEvent::Delta { content, .. } => text.push_str(content),
            ChatStreamEvent::Done { .. } => done = true,
            ChatStreamEvent::Error { error, .. } => {
                panic!("erreur chat: {}", error.message);
            }
            _ => {}
        }
    }
    (text, done)
}

async fn wait_done(sink: &Sink, ms: u64) -> bool {
    let t = std::time::Instant::now();
    while t.elapsed() < Duration::from_millis(ms) {
        if sink.0.lock().iter().any(|ev| {
            matches!(
                ev,
                ChatStreamEvent::Done { .. } | ChatStreamEvent::Error { .. }
            )
        }) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    false
}

fn tiny_chat(model: &str) -> ChatStartReq {
    ChatStartReq {
        model: model.to_string(),
        messages: vec![ChatMessage {
            role: ChatRole::User,
            content: "Réponds simplement « pong ».".into(),
        }],
        options: ChatOptions {
            num_ctx: 2048,
            temperature: 0.0,
            top_p: None,
            num_predict: Some(16),
            seed: None,
            stop: None,
        },
        keep_alive: None,
        format: None,
        think: None,
        provider_id: None,
    }
}

// --------------------------------------------------------------------------
// P1-1 : KeyringStore -> Windows Credential Manager (bout-en-bout, cmdkey).
// --------------------------------------------------------------------------

#[cfg(windows)]
#[test]
#[ignore = "P1-1 : écrit réellement dans le Windows Credential Manager"]
fn credential_manager_roundtrip() {
    // Identifiant unique pour éviter toute collision si le test est rejoué en parallèle.
    let account = format!("cartouche-p1-test-{}", uuid::Uuid::new_v4().simple());
    let secret = "sk-test-p1-ne-pas-utiliser-ailleurs";
    let store = KeyringStore;

    // Absent au départ.
    assert!(
        !store.has(&account),
        "le compte {account} ne doit pas pré-exister dans le trousseau"
    );
    // Écrit.
    store.set(&account, secret).expect("set doit réussir");
    assert!(store.has(&account), "set doit rendre has(..) vrai");
    // Relit la valeur exacte.
    let got = store.get(&account).expect("get doit réussir");
    assert_eq!(got.as_deref(), Some(secret), "roundtrip bit à bit");

    // Vérification externe via `cmdkey /list` : on cherche le service
    // `fr.cartouche.app` dans la sortie. Le format du Target peut varier selon
    // le backend keyring (wincred concatène souvent service + account sous un
    // préfixe « LegacyGeneric »), donc on cherche juste la mention du service.
    let out = Command::new("cmdkey")
        .arg("/list")
        .output()
        .expect("cmdkey disponible");
    let listing = String::from_utf8_lossy(&out.stdout).to_string()
        + &String::from_utf8_lossy(&out.stderr);
    assert!(
        listing.contains("fr.cartouche.app"),
        "le service fr.cartouche.app doit figurer dans la sortie de cmdkey /list (sortie reçue : {} octets)",
        listing.len()
    );

    // Supprime et vérifie l'idempotence.
    store.delete(&account).expect("delete doit réussir");
    assert!(!store.has(&account), "delete doit rendre has(..) faux");
    store.delete(&account).expect("delete est idempotent");
}

// --------------------------------------------------------------------------
// P1-2 : Ollama local réel (127.0.0.1:11434).
// --------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
#[ignore = "P1-2 : nécessite Ollama local en marche avec au moins un modèle"]
async fn ollama_local_tags_and_chat() {
    let base = "http://127.0.0.1:11434";
    let http = reqwest::Client::new();

    // Sondage brut de l'API des tags : ne dépend ni de `Core` ni de `ProviderManager`.
    let tags: serde_json::Value = match timeout(
        Duration::from_secs(5),
        http.get(format!("{base}/api/tags")).send(),
    )
    .await
    {
        Ok(Ok(resp)) if resp.status().is_success() => resp.json().await.unwrap(),
        _ => {
            eprintln!("ollama injoignable, test ignoré");
            return;
        }
    };
    let models: Vec<String> = tags["models"]
        .as_array()
        .unwrap_or(&vec![])
        .iter()
        .filter_map(|m| m["name"].as_str().map(str::to_string))
        .collect();
    assert!(!models.is_empty(), "au moins un modèle doit être installé");

    // Prend un petit modèle de préférence (contient « 4b » ou « mini » ou « 3.2 »),
    // sinon le premier.
    let preferred = ["4b", "mini", "3.2", "3b"]
        .iter()
        .find_map(|needle| models.iter().find(|m| m.to_lowercase().contains(needle)))
        .cloned()
        .unwrap_or_else(|| models[0].clone());

    // Chat via `/api/chat` en stream NDJSON, sans passer par `Core` : on vérifie
    // le comportement brut d'Ollama tel que consommé par l'application.
    let body = serde_json::json!({
        "model": preferred,
        "stream": true,
        "messages": [{"role": "user", "content": "Réponds « pong »."}],
        "options": {"num_predict": 8, "temperature": 0.0}
    });
    // Premier appel : le modèle peut avoir besoin d'être chargé en VRAM/RAM.
    let resp = timeout(
        Duration::from_secs(120),
        http.post(format!("{base}/api/chat"))
            .json(&body)
            .send(),
    )
    .await
    .expect("délai dépassé à l'envoi (chargement du modèle ?)")
    .expect("envoi OK");
    assert!(
        resp.status().is_success(),
        "chat local statut {}",
        resp.status()
    );

    let text = timeout(Duration::from_secs(120), resp.text())
        .await
        .expect("délai lecture flux")
        .expect("texte lu");
    // Dernière ligne NDJSON contient "done":true.
    let last_done = text
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .any(|v| v["done"].as_bool() == Some(true));
    assert!(last_done, "le flux doit se terminer sur done:true");
    eprintln!("ollama_local_tags_and_chat : modèle testé = {preferred}");
}

// --------------------------------------------------------------------------
// P1-3 : OpenAI réel via ProviderManager + KeyringStore.
// --------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
#[ignore = "P1-3 : nécessite la variable d'environnement OPENAI_API_KEY"]
async fn openai_real_list_and_chat() {
    let key = match std::env::var("OPENAI_API_KEY") {
        Ok(k) if !k.trim().is_empty() => k,
        _ => {
            eprintln!("OPENAI_API_KEY absente, test ignoré");
            return;
        }
    };
    let id = format!("openai-p1-{}", uuid::Uuid::new_v4().simple());
    let secrets: Arc<dyn SecretStore> = Arc::new(KeyringStore);
    let mgr = ProviderManager::new(Handle::current(), reqwest::Client::new(), secrets.clone());

    // Upsert + pose de la clé dans le trousseau réel.
    let info = mgr
        .upsert(ProviderUpsertReq {
            id: id.clone(),
            kind: ProviderKind::OpenaiCompat,
            label: "OpenAI (test P1)".into(),
            base_url: "https://api.openai.com".into(),
            enabled: true,
            default_model: Some("gpt-4o-mini".into()),
        })
        .expect("upsert OK");
    assert!(info.is_remote, "api.openai.com doit être marqué distant");
    assert!(!info.has_key, "aucune clé avant set_key");
    mgr.set_key(&id, &key).expect("set_key OK");
    assert!(mgr.list()[0].has_key);

    // list_models : premier vrai appel distant.
    let models = timeout(Duration::from_secs(20), mgr.models(&id))
        .await
        .expect("délai")
        .expect("liste modèles");
    assert!(!models.is_empty(), "liste de modèles non vide");
    assert!(
        models.iter().any(|m| m.name.starts_with("gpt-")),
        "au moins un modèle gpt-*"
    );

    // Chat court contre gpt-4o-mini.
    let sink = Arc::new(Sink::default());
    let req = tiny_chat("gpt-4o-mini");
    let rid = mgr
        .chat(&id, req, "10m".into(), sink.clone())
        .await
        .expect("chat lancé");
    assert!(!rid.is_empty());
    let ok = wait_done(&sink, 30_000).await;
    assert!(ok, "le chat OpenAI doit se terminer");
    let (text, done) = drain(&sink);
    assert!(done, "Done attendu");
    assert!(!text.is_empty(), "texte non vide attendu");
    eprintln!(
        "openai_real_list_and_chat : {} modèles vus, réponse {} car",
        models.len(),
        text.len()
    );

    // Nettoyage : supprime le fournisseur et la clé du trousseau.
    mgr.remove(&id).expect("remove OK");
    assert!(!secrets.has(&id), "clé effacée du trousseau après remove");
}

// --------------------------------------------------------------------------
// P1-4 : Anthropic réel via ProviderManager + KeyringStore.
// --------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread")]
#[ignore = "P1-4 : nécessite la variable d'environnement ANTHROPIC_API_KEY"]
async fn anthropic_real_list_and_chat() {
    let key = match std::env::var("ANTHROPIC_API_KEY") {
        Ok(k) if !k.trim().is_empty() => k,
        _ => {
            eprintln!("ANTHROPIC_API_KEY absente, test ignoré");
            return;
        }
    };
    let id = format!("anthropic-p1-{}", uuid::Uuid::new_v4().simple());
    let secrets: Arc<dyn SecretStore> = Arc::new(KeyringStore);
    let mgr = ProviderManager::new(Handle::current(), reqwest::Client::new(), secrets.clone());

    let info = mgr
        .upsert(ProviderUpsertReq {
            id: id.clone(),
            kind: ProviderKind::Anthropic,
            label: "Anthropic (test P1)".into(),
            base_url: "https://api.anthropic.com".into(),
            enabled: true,
            default_model: Some("claude-haiku-4-5".into()),
        })
        .expect("upsert OK");
    assert!(info.is_remote);
    mgr.set_key(&id, &key).expect("set_key OK");

    let models = timeout(Duration::from_secs(20), mgr.models(&id))
        .await
        .expect("délai")
        .expect("liste modèles");
    assert!(!models.is_empty(), "liste de modèles non vide");
    assert!(
        models.iter().any(|m| m.name.starts_with("claude-")),
        "au moins un modèle claude-*"
    );

    let sink = Arc::new(Sink::default());
    let req = tiny_chat("claude-haiku-4-5");
    let _rid = mgr
        .chat(&id, req, "10m".into(), sink.clone())
        .await
        .expect("chat lancé");
    let ok = wait_done(&sink, 30_000).await;
    assert!(ok, "le chat Anthropic doit se terminer");
    let (text, done) = drain(&sink);
    assert!(done);
    assert!(!text.is_empty());
    eprintln!(
        "anthropic_real_list_and_chat : {} modèles vus, réponse {} car",
        models.len(),
        text.len()
    );

    mgr.remove(&id).expect("remove OK");
    assert!(!secrets.has(&id));
}
