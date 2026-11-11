// SPDX-License-Identifier: GPL-3.0-or-later
//! Ollama simulé au travers du `Core` : réglages `ai.*`, conversations du projet (AI-15, AI-16).

mod common;

use std::sync::Arc;
use std::time::Duration;

use cartouche_lib::ipc::types::*;
use cartouche_lib::ollama::ChatSink;
use common::*;
use parking_lot::Mutex;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Default)]
struct Sink(Mutex<Vec<ChatStreamEvent>>);
impl ChatSink for Sink {
    fn send(&self, ev: ChatStreamEvent) {
        self.0.lock().push(ev);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn chat_via_settings_host_and_history() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"version": "0.13.2"})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/api/ps"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({"models": [{"name": "qwen3.5:4b", "size": 1, "size_vram": 1}]}),
            ),
        )
        .mount(&server)
        .await;
    let body = "{\"message\":{\"content\":\"Voici \"},\"done\":false}\n{\"message\":{\"content\":\"```latex\\n\\\\section{A}\\n```\"},\"done\":false}\n{\"done\":true,\"done_reason\":\"stop\",\"eval_count\":5,\"eval_duration\":100000000}\n";
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/x-ndjson"))
        .mount(&server)
        .await;

    let e = env_with("simple");
    let patch = json!({"ai.ollamaHost": server.uri()})
        .as_object()
        .unwrap()
        .clone();
    cartouche_lib::ipc::commands::settings::apply_settings(&e.core, SettingsScope::User, patch)
        .unwrap();
    let st = e.core.ollama.probe().await;
    assert_eq!(st.state, OllamaState::Online);
    let sink = Arc::new(Sink::default());
    let req = ChatStartReq {
        model: "qwen3.5:4b".into(),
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
        provider_id: None,
    };
    e.core
        .ollama
        .chat_start(req, "10m".into(), sink.clone())
        .await
        .unwrap();
    assert!(
        wait_for(
            || sink
                .0
                .lock()
                .iter()
                .any(|e| matches!(e, ChatStreamEvent::Done { .. })),
            3000
        )
        .await
    );
    let text: String = sink
        .0
        .lock()
        .iter()
        .filter_map(|e| {
            if let ChatStreamEvent::Delta { content, .. } = e {
                Some(content.clone())
            } else {
                None
            }
        })
        .collect();
    assert!(text.contains("\\section{A}"));
    // Pas d'événement `loading` : le modèle est déjà chargé.
    assert!(
        !sink
            .0
            .lock()
            .iter()
            .any(|e| matches!(e, ChatStreamEvent::Loading { .. }))
    );
    assert!(e.core.ollama.last_tps.lock().is_some());

    // Historique : global sans projet, puis dans `.cartouche/chats` du projet.
    let g = e.core.chats.create("Global", None).unwrap();
    assert_eq!(e.core.chats.list()[0].id, g.id);
    let dir = e.project_dir("simple");
    e.core.open_project(&dir.to_string_lossy()).unwrap();
    assert!(e.core.chats.list().is_empty());
    let c = e
        .core
        .chats
        .create("Bonjour", Some("qwen3.5:4b".into()))
        .unwrap();
    e.core
        .chats
        .append(
            &c.id,
            &[ChatTurnRecord {
                id: "t".into(),
                role: ChatRole::User,
                content: "Bonjour".into(),
                model: None,
                at_ms: now_ms(),
                chips: vec![],
                stats: None,
                error: None,
            }],
        )
        .unwrap();
    assert!(
        dir.join(".cartouche/chats")
            .join(format!("{}.jsonl", c.id))
            .is_file()
    );
    assert_eq!(
        std::fs::read_to_string(dir.join(".cartouche/.gitignore")).unwrap(),
        "workspace.json\nchats/\n"
    );
    assert_eq!(e.core.chats.load(&c.id).unwrap().turns.len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn disabled_ai_makes_no_network_probe() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"version": "x"})))
        .expect(0)
        .mount(&server)
        .await;
    let e = env_with("simple");
    let patch = json!({"ai.ollamaHost": server.uri(), "ai.enabled": false})
        .as_object()
        .unwrap()
        .clone();
    cartouche_lib::ipc::commands::settings::apply_settings(&e.core, SettingsScope::User, patch)
        .unwrap();
    let st = e.core.ollama.probe().await;
    assert_ne!(st.state, OllamaState::Online);
    tokio::time::sleep(Duration::from_millis(50)).await;
}
