// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests `wiremock` (7.3) : sonde, modèles, rôles, flux de chat, erreurs, annulation, pull.

use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use serde_json::json;
use wiremock::matchers::{body_partial_json, method, path};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate};

use super::*;
use crate::ipc::events::RecordingSink;

#[derive(Default)]
struct Collect(Mutex<Vec<ChatStreamEvent>>);
impl ChatSink for Collect {
    fn send(&self, ev: ChatStreamEvent) {
        self.0.lock().push(ev);
    }
}

fn ndjson(lines: &[serde_json::Value]) -> String {
    lines.iter().map(|l| l.to_string() + "\n").collect()
}

async fn svc(server: &MockServer) -> (Arc<OllamaService>, Arc<RecordingSink>, tempfile::TempDir) {
    let rec = RecordingSink::new();
    let d = tempfile::tempdir().unwrap();
    let s = OllamaService::new(
        tokio::runtime::Handle::current(),
        Emitter(rec.clone()),
        reqwest::Client::new(),
        d.path().join("show.json"),
    );
    s.configure(&server.uri(), true);
    (s, rec, d)
}

async fn mount_basics(server: &MockServer, loaded: bool) {
    Mock::given(method("GET"))
        .and(path("/api/version"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"version": "0.13.2"})))
        .mount(server)
        .await;
    let models = if loaded {
        json!({"models": [{"name": "qwen3.5:4b", "size": 3_000_000_000u64, "size_vram": 2_900_000_000u64, "expires_at": "2026-11-08T19:00:00Z"}]})
    } else {
        json!({"models": []})
    };
    Mock::given(method("GET"))
        .and(path("/api/ps"))
        .respond_with(ResponseTemplate::new(200).set_body_json(models))
        .mount(server)
        .await;
    Mock::given(method("GET")).and(path("/api/tags")).respond_with(ResponseTemplate::new(200).set_body_json(json!({"models": [
        {"name": "qwen3.5:4b", "digest": "d1", "size": 2_600_000_000u64, "modified_at": "2026-10-01T10:00:00Z", "details": {"family": "qwen35", "parameter_size": "4B", "quantization_level": "Q4_K_M"}},
        {"name": "qwen2.5-coder:1.5b-base", "digest": "d2", "size": 986_000_000u64, "details": {}},
        {"name": "nomic-embed-text:latest", "digest": "d3", "size": 274_000_000u64}
    ]}))).mount(server).await;
}

struct ShowResp;
impl Respond for ShowResp {
    fn respond(&self, req: &Request) -> ResponseTemplate {
        let v: serde_json::Value = serde_json::from_slice(&req.body).unwrap();
        let body = match v["model"].as_str().unwrap() {
            "qwen3.5:4b" => {
                json!({"capabilities": ["completion", "tools", "thinking"], "template": "{{ .Prompt }}", "model_info": {"qwen35.context_length": 262144}})
            }
            "qwen2.5-coder:1.5b-base" => {
                json!({"capabilities": ["completion"], "template": "<|fim_prefix|>{{ .Prompt }}<|fim_suffix|>{{ .Suffix }}<|fim_middle|>", "model_info": {"qwen2.context_length": 32768}})
            }
            _ => {
                json!({"capabilities": ["embedding"], "template": "", "model_info": {"nomic-bert.context_length": 2048}})
            }
        };
        ResponseTemplate::new(200).set_body_json(body)
    }
}

#[tokio::test]
async fn probe_and_status_events() {
    let server = MockServer::start().await;
    mount_basics(&server, true).await;
    let (s, rec, _d) = svc(&server).await;
    let st = s.probe().await;
    assert_eq!(st.state, OllamaState::Online);
    assert_eq!(st.version.as_deref(), Some("0.13.2"));
    assert_eq!(st.loaded[0].name, "qwen3.5:4b");
    assert!(st.loaded[0].expires_at_ms.is_some());
    assert_eq!(rec.of(events::OLLAMA_STATUS).len(), 1);
    // Même état : pas de nouvel événement.
    s.probe().await;
    assert_eq!(rec.of(events::OLLAMA_STATUS).len(), 1);
}

#[tokio::test]
async fn offline_and_disabled() {
    let rec = RecordingSink::new();
    let d = tempfile::tempdir().unwrap();
    let s = OllamaService::new(
        tokio::runtime::Handle::current(),
        Emitter(rec.clone()),
        reqwest::Client::new(),
        d.path().join("c.json"),
    );
    s.configure("http://127.0.0.1:9", true);
    let st = s.probe().await;
    assert!(matches!(
        st.state,
        OllamaState::Offline | OllamaState::NotInstalled
    ));
    let e = s.list_models().await.unwrap_err();
    assert_eq!(e.code, ErrorCode::OllamaOffline);
    assert_eq!(e.message, "Ollama ne répond pas sur 127.0.0.1:9.");
    s.configure("http://127.0.0.1:9", false);
    let e = s
        .chat_start(chat_req("x"), "10m".into(), Arc::new(Collect::default()))
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::OllamaOffline);
}

#[tokio::test]
async fn models_roles_and_show_cache() {
    let server = MockServer::start().await;
    mount_basics(&server, true).await;
    Mock::given(method("POST"))
        .and(path("/api/show"))
        .respond_with(ShowResp)
        .expect(3)
        .mount(&server)
        .await;
    let (s, _rec, d) = svc(&server).await;
    let m = s.list_models().await.unwrap();
    assert_eq!(m.len(), 3);
    assert_eq!(m[0].roles, vec![ModelRole::Chat]);
    assert!(m[0].loaded);
    assert_eq!(
        (
            m[0].context_length,
            m[0].quantization.as_deref(),
            m[0].parameter_size.as_deref()
        ),
        (Some(262144), Some("Q4_K_M"), Some("4B"))
    );
    assert_eq!(m[1].roles, vec![ModelRole::Chat, ModelRole::Fim]);
    assert_eq!(m[2].roles, vec![ModelRole::Embedding]);
    assert!(m[0].modified_at_ms > 0);
    // Deuxième appel : cache par digest (expect(3) vérifié à la destruction du serveur).
    s.list_models().await.unwrap();
    assert!(d.path().join("show.json").exists());
}

fn chat_req(model: &str) -> ChatStartReq {
    ChatStartReq {
        model: model.into(),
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
    }
}

async fn run_chat(s: &Arc<OllamaService>, req: ChatStartReq) -> Vec<ChatStreamEvent> {
    let c = Arc::new(Collect::default());
    s.chat_start(req, "10m".into(), c.clone()).await.unwrap();
    for _ in 0..300 {
        if c.0.lock().iter().any(|e| {
            matches!(
                e,
                ChatStreamEvent::Done { .. } | ChatStreamEvent::Error { .. }
            )
        }) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    c.0.lock().clone()
}

#[tokio::test]
async fn chat_stream_order_loading_deltas_done() {
    let server = MockServer::start().await;
    mount_basics(&server, false).await;
    let body = ndjson(&[
        json!({"model": "qwen3.5:4b", "message": {"role": "assistant", "content": "Bon"}, "done": false}),
        json!({"model": "qwen3.5:4b", "message": {"role": "assistant", "content": "jour", "thinking": ""}, "done": false}),
        json!({"model": "qwen3.5:4b", "message": {"role": "assistant", "content": " !"}, "done": false}),
        json!({"done": true, "done_reason": "stop", "prompt_eval_count": 12, "eval_count": 3, "eval_duration": 100_000_000u64, "load_duration": 5_000_000u64, "prompt_eval_duration": 20_000_000u64, "total_duration": 130_000_000u64}),
    ]);
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .and(body_partial_json(json!({"model": "qwen3.5:4b", "stream": true, "keep_alive": "10m", "options": {"num_ctx": 16384}})))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/x-ndjson"))
        .mount(&server)
        .await;
    let (s, _rec, _d) = svc(&server).await;
    let ev = run_chat(&s, chat_req("qwen3.5:4b")).await;
    assert!(
        matches!(&ev[0], ChatStreamEvent::Loading { model, size_bytes: Some(2_600_000_000) } if model == "qwen3.5:4b")
    );
    let text: String = ev
        .iter()
        .filter_map(|e| {
            if let ChatStreamEvent::Delta { content, .. } = e {
                Some(content.as_str())
            } else {
                None
            }
        })
        .collect();
    assert_eq!(text, "Bonjour !");
    let last = ev.last().unwrap();
    match last {
        ChatStreamEvent::Done { stats, done_reason } => {
            assert_eq!(done_reason.as_deref(), Some("stop"));
            assert_eq!(
                (stats.prompt_tokens, stats.eval_tokens, stats.total_ms),
                (12, 3, 130)
            );
            assert_eq!(stats.tokens_per_second, Some(30.0));
        }
        other => panic!("{other:?}"),
    }
    // Exactement un événement terminal, en dernier.
    assert_eq!(
        ev.iter()
            .filter(|e| matches!(
                e,
                ChatStreamEvent::Done { .. } | ChatStreamEvent::Error { .. }
            ))
            .count(),
        1
    );
    // Sérialisation du contrat.
    let j = serde_json::to_value(last).unwrap();
    assert_eq!(j["type"], "done");
    assert!(j["stats"]["firstTokenMs"].is_number());
}

#[tokio::test]
async fn chat_errors() {
    let server = MockServer::start().await;
    mount_basics(&server, true).await;
    let (s, _rec, _d) = svc(&server).await;
    // Modèle absent.
    let e = s
        .chat_start(
            chat_req("inconnu:7b"),
            "10m".into(),
            Arc::new(Collect::default()),
        )
        .await
        .unwrap_err();
    assert_eq!(e.code, ErrorCode::ModelNotFound);
    // Contexte dépassé (done_reason = length).
    let body = ndjson(&[
        json!({"message": {"content": "abc"}, "done": false}),
        json!({"done": true, "done_reason": "length", "eval_count": 1}),
    ]);
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/x-ndjson"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    let ev = run_chat(&s, chat_req("qwen3.5:4b")).await;
    match ev.last().unwrap() {
        ChatStreamEvent::Error { error } => {
            assert!(error.message.starts_with(client::CONTEXT_EXCEEDED))
        }
        other => panic!("{other:?}"),
    }
    // Erreur au milieu du flux.
    let body = ndjson(&[
        json!({"message": {"content": "x"}, "done": false}),
        json!({"error": "model runner has unexpectedly stopped"}),
    ]);
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/x-ndjson"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    let ev = run_chat(&s, chat_req("qwen3.5:4b")).await;
    assert!(
        matches!(ev.last().unwrap(), ChatStreamEvent::Error { error } if error.code == ErrorCode::Network)
    );
    // Flux coupé sans `done`.
    let body = ndjson(&[json!({"message": {"content": "x"}, "done": false})]);
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/x-ndjson"))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    let ev = run_chat(&s, chat_req("qwen3.5:4b")).await;
    assert!(
        matches!(ev.last().unwrap(), ChatStreamEvent::Error { error } if error.code == ErrorCode::Network)
    );
    // HTTP 500 contenant « context ».
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(500)
                .set_body_json(json!({"error": "input exceeds context length"})),
        )
        .up_to_n_times(1)
        .mount(&server)
        .await;
    let ev = run_chat(&s, chat_req("qwen3.5:4b")).await;
    assert!(
        matches!(ev.last().unwrap(), ChatStreamEvent::Error { error } if error.message.starts_with(client::CONTEXT_EXCEEDED))
    );
}

#[tokio::test]
async fn chat_cancel_under_100ms() {
    let server = MockServer::start().await;
    mount_basics(&server, true).await;
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_secs(10))
                .set_body_raw("", "application/x-ndjson"),
        )
        .mount(&server)
        .await;
    let (s, _rec, _d) = svc(&server).await;
    let c = Arc::new(Collect::default());
    let id = s
        .chat_start(chat_req("qwen3.5:4b"), "10m".into(), c.clone())
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(50)).await;
    let t = std::time::Instant::now();
    s.chat_cancel(&id);
    for _ in 0..100 {
        if !c.0.lock().is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(2)).await;
    }
    assert!(
        t.elapsed() < Duration::from_millis(100),
        "annulation en {:?}",
        t.elapsed()
    );
    let ev = c.0.lock().clone();
    assert_eq!(ev.len(), 1);
    assert!(
        matches!(&ev[0], ChatStreamEvent::Error { error } if error.code == ErrorCode::Cancelled)
    );
}

#[tokio::test]
async fn deltas_are_coalesced() {
    let server = MockServer::start().await;
    mount_basics(&server, true).await;
    let mut lines: Vec<serde_json::Value> = (0..200)
        .map(|i| json!({"message": {"content": format!("{i} ")}, "done": false}))
        .collect();
    lines.push(json!({"done": true, "done_reason": "stop"}));
    Mock::given(method("POST"))
        .and(path("/api/chat"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(ndjson(&lines), "application/x-ndjson"),
        )
        .mount(&server)
        .await;
    let (s, _rec, _d) = svc(&server).await;
    let ev = run_chat(&s, chat_req("qwen3.5:4b")).await;
    let deltas = ev
        .iter()
        .filter(|e| matches!(e, ChatStreamEvent::Delta { .. }))
        .count();
    assert!(
        deltas < 20,
        "{deltas} deltas pour 200 morceaux reçus d'un coup"
    );
    let text: String = ev
        .iter()
        .filter_map(|e| {
            if let ChatStreamEvent::Delta { content, .. } = e {
                Some(content.clone())
            } else {
                None
            }
        })
        .collect();
    assert!(text.starts_with("0 1 2 ") && text.ends_with("199 "));
}

#[tokio::test]
async fn pull_progress_and_done() {
    let server = MockServer::start().await;
    mount_basics(&server, true).await;
    let mut lines = vec![json!({"status": "pulling manifest"})];
    for i in 0..50 {
        lines.push(
            json!({"status": "pulling abc", "digest": "abc", "total": 1000, "completed": i * 20}),
        );
    }
    lines.push(json!({"status": "verifying sha256 digest"}));
    lines.push(json!({"status": "success"}));
    Mock::given(method("POST"))
        .and(path("/api/pull"))
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(ndjson(&lines), "application/x-ndjson"),
        )
        .mount(&server)
        .await;
    let (s, rec, _d) = svc(&server).await;
    let id = s.pull("qwen3.5:4b").await.unwrap();
    for _ in 0..300 {
        if !rec.of(events::OLLAMA_PULL_DONE).is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let done = rec.of(events::OLLAMA_PULL_DONE);
    assert_eq!(done[0]["ok"], true);
    assert_eq!(done[0]["pullId"], id.as_str());
    let prog = rec.of(events::OLLAMA_PULL_PROGRESS);
    assert!(
        prog.len() <= 4,
        "progression limitée à 4/s : {}",
        prog.len()
    );
    assert_eq!(prog.last().unwrap()["status"], "success");
    assert_eq!(
        s.pull_cancel("inconnu").unwrap_err().code,
        ErrorCode::NotFound
    );
}

#[tokio::test]
async fn pull_busy_and_error() {
    let server = MockServer::start().await;
    mount_basics(&server, true).await;
    Mock::given(method("POST"))
        .and(path("/api/pull"))
        .and(body_partial_json(json!({"model": "lent"})))
        .respond_with(
            ResponseTemplate::new(200)
                .set_delay(Duration::from_secs(5))
                .set_body_raw("", "application/x-ndjson"),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/api/pull"))
        .and(body_partial_json(json!({"model": "absent"})))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            ndjson(&[json!({"error": "pull model manifest: file does not exist"})]),
            "application/x-ndjson",
        ))
        .mount(&server)
        .await;
    let (s, rec, _d) = svc(&server).await;
    let id = s.pull("lent").await.unwrap();
    assert_eq!(s.pull("lent").await.unwrap_err().code, ErrorCode::Busy);
    s.pull_cancel(&id).unwrap();
    s.pull("absent").await.unwrap();
    for _ in 0..300 {
        if rec.of(events::OLLAMA_PULL_DONE).len() >= 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    let done = rec.of(events::OLLAMA_PULL_DONE);
    assert_eq!(done.len(), 2);
    let codes: Vec<&str> = done
        .iter()
        .map(|d| d["error"]["code"].as_str().unwrap())
        .collect();
    assert!(
        codes.contains(&"cancelled") && codes.contains(&"modelNotFound"),
        "{codes:?}"
    );
}

#[tokio::test]
async fn generate_stream_extension_point() {
    let server = MockServer::start().await;
    let body = ndjson(&[
        json!({"response": "\\frac"}),
        json!({"response": "{a}{b}"}),
        json!({"done": true, "eval_count": 2, "eval_duration": 10_000_000u64}),
    ]);
    Mock::given(method("POST"))
        .and(path("/api/generate"))
        .and(body_partial_json(json!({"suffix": "$", "raw": true})))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/x-ndjson"))
        .mount(&server)
        .await;
    let c = client::OllamaClient::new(reqwest::Client::new(), &server.uri());
    let mut out = String::new();
    let req = client::GenerateReq {
        model: "qwen2.5-coder:1.5b-base".into(),
        prompt: "$".into(),
        suffix: Some("$".into()),
        raw: true,
        options: json!({"num_predict": 32}),
    };
    let st = c
        .generate_stream(&req, CancellationToken::new(), |t| out.push_str(t))
        .await
        .unwrap();
    assert_eq!(out, "\\frac{a}{b}");
    assert_eq!(st.eval_tokens, 2);
}
