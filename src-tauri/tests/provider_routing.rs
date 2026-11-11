// SPDX-License-Identifier: GPL-3.0-or-later
//! Fournisseurs distants au travers du `Core` (Palier 1b) : persistance de la
//! liste dans `ai.providers`, routage du chat distant en flux, et garde-fou
//! d'egress (la clé API ne touche jamais le fichier de réglages).

mod common;

use std::sync::Arc;

use cartouche_lib::ipc::types::*;
use cartouche_lib::ollama::ChatSink;
use cartouche_lib::provider::ProviderKind;
use common::*;
use parking_lot::Mutex;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Default)]
struct Sink(Mutex<Vec<ChatStreamEvent>>);
impl ChatSink for Sink {
    fn send(&self, ev: ChatStreamEvent) {
        self.0.lock().push(ev);
    }
}

fn upsert(id: &str, base_url: &str) -> ProviderUpsertReq {
    ProviderUpsertReq {
        id: id.to_string(),
        kind: ProviderKind::OpenaiCompat,
        label: "OpenAI simulé".into(),
        base_url: base_url.to_string(),
        enabled: true,
        default_model: Some("gpt".into()),
    }
}

fn chat_req(provider_id: &str) -> ChatStartReq {
    ChatStartReq {
        model: "gpt".into(),
        messages: vec![ChatMessage {
            role: ChatRole::User,
            content: "Bonjour".into(),
        }],
        options: ChatOptions {
            num_ctx: 16384,
            temperature: 0.3,
            top_p: None,
            num_predict: None,
            seed: None,
            stop: None,
        },
        keep_alive: None,
        format: None,
        think: None,
        provider_id: Some(provider_id.to_string()),
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn remote_provider_persists_and_chat_streams() {
    let server = MockServer::start().await;
    let body = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Voici \"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"la suite\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":4,\"completion_tokens\":2}}\n\n",
        "data: [DONE]\n\n",
    );
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(
            ResponseTemplate::new(200)
                .insert_header("content-type", "text/event-stream")
                .set_body_string(body),
        )
        .mount(&server)
        .await;

    let e = env_with("simple");

    // La liste démarre vide (aucun appel distant au démarrage : garde-fou d'egress).
    assert!(e.core.providers.list().is_empty());

    let info = e
        .core
        .providers
        .upsert(upsert("openai", &server.uri()))
        .unwrap();
    // wiremock écoute sur 127.0.0.1 : considéré local (comme LM Studio), pas « distant ».
    assert!(!info.is_remote);
    assert!(!info.has_key);
    e.core.providers.set_key("openai", "sk-secret-123").unwrap();
    assert!(e.core.providers.list()[0].has_key);

    // Persistance dans les réglages (`ai.providers`), sans la clé.
    let stored = e.core.setting("ai.providers");
    let arr = stored.as_array().expect("ai.providers est un tableau");
    assert_eq!(arr.len(), 1);
    assert_eq!(arr[0]["id"], "openai");
    assert_eq!(arr[0]["baseUrl"], server.uri());

    // La clé API ne figure jamais dans le fichier de réglages sur le disque.
    let settings_file = e.tmp.path().join("cfg/config/settings.json");
    let on_disk = std::fs::read_to_string(&settings_file).unwrap();
    assert!(
        !on_disk.contains("sk-secret-123"),
        "la clé API ne doit jamais toucher le disque"
    );

    // Routage du chat distant : flux coalescé jusqu'à Done.
    let sink = Arc::new(Sink::default());
    let keep = "10m".to_string();
    e.core
        .providers
        .chat("openai", chat_req("openai"), keep, sink.clone())
        .await
        .unwrap();
    let ok = wait_for(
        || {
            sink.0.lock().iter().any(|ev| {
                matches!(
                    ev,
                    ChatStreamEvent::Done { .. } | ChatStreamEvent::Error { .. }
                )
            })
        },
        3000,
    )
    .await;
    assert!(ok, "le flux distant doit se terminer");
    let evs = sink.0.lock();
    let text: String = evs
        .iter()
        .filter_map(|ev| match ev {
            ChatStreamEvent::Delta { content, .. } => Some(content.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(text, "Voici la suite");
    assert!(matches!(evs.last(), Some(ChatStreamEvent::Done { .. })));
}

#[tokio::test(flavor = "multi_thread")]
async fn remove_deletes_key_and_persisted_entry() {
    let e = env_with("simple");
    e.core
        .providers
        .upsert(upsert("p", "https://api.example.test"))
        .unwrap();
    e.core.providers.set_key("p", "sk-x").unwrap();
    e.core.providers.remove("p").unwrap();
    assert!(e.core.providers.list().is_empty());
    assert_eq!(
        e.core.setting("ai.providers").as_array().map(|a| a.len()),
        Some(0)
    );
}
