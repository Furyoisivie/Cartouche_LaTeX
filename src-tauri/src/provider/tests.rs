// SPDX-License-Identifier: GPL-3.0-or-later
//! Tests `wiremock` des clients distants (OpenAI compatible, Anthropic) et des
//! utilitaires (api_url, is_remote, decoupage SSE).
use parking_lot::Mutex;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use super::*;
use crate::ipc::error::ErrorCode;
use crate::ipc::types::{ChatMessage, ChatOptions, ChatRole, ChatStartReq};
use crate::ollama::client::ChatEnd;

fn req(model: &str) -> ChatStartReq {
    ChatStartReq {
        model: model.to_string(),
        messages: vec![
            ChatMessage {
                role: ChatRole::System,
                content: "Tu es concis.".into(),
            },
            ChatMessage {
                role: ChatRole::User,
                content: "Bonjour".into(),
            },
        ],
        options: ChatOptions {
            num_ctx: 4096,
            temperature: 0.2,
            top_p: Some(0.9),
            num_predict: Some(256),
            seed: None,
            stop: None,
        },
        keep_alive: None,
        format: None,
        think: None,
        provider_id: None,
    }
}

fn sse(body: &str) -> ResponseTemplate {
    ResponseTemplate::new(200)
        .insert_header("content-type", "text/event-stream")
        .set_body_string(body.to_string())
}

#[test]
fn api_url_handles_v1_suffix() {
    assert_eq!(
        api_url("http://h:1234", "models"),
        "http://h:1234/v1/models"
    );
    assert_eq!(
        api_url("http://h:1234/", "models"),
        "http://h:1234/v1/models"
    );
    assert_eq!(
        api_url("http://h:1234/v1", "models"),
        "http://h:1234/v1/models"
    );
    assert_eq!(
        api_url("https://api.openai.com/v1/", "chat/completions"),
        "https://api.openai.com/v1/chat/completions"
    );
}

#[test]
fn remote_detection() {
    let mk = |kind, url: &str| ProviderConfig {
        id: "p".into(),
        kind,
        label: "x".into(),
        base_url: url.into(),
        enabled: true,
        default_model: None,
    };
    assert!(!mk(ProviderKind::Ollama, "http://example.com").is_remote());
    assert!(!mk(ProviderKind::OpenaiCompat, "http://127.0.0.1:1234").is_remote());
    assert!(!mk(ProviderKind::OpenaiCompat, "http://localhost:1234/v1").is_remote());
    assert!(mk(ProviderKind::OpenaiCompat, "https://api.openai.com").is_remote());
    assert!(mk(ProviderKind::Anthropic, "https://api.anthropic.com").is_remote());
}

#[tokio::test]
async fn openai_chat_stream_collects_deltas_and_usage() {
    let server = MockServer::start().await;
    let body = concat!(
        "data: {\"choices\":[{\"delta\":{\"content\":\"Bonjour \"}}]}\n\n",
        "data: {\"choices\":[{\"delta\":{\"content\":\"a toi\"},\"finish_reason\":\"stop\"}]}\n\n",
        "data: {\"choices\":[],\"usage\":{\"prompt_tokens\":5,\"completion_tokens\":3}}\n\n",
        "data: [DONE]\n\n",
    );
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(sse(body))
        .mount(&server)
        .await;

    let c = openai::OpenAiClient::new(reqwest::Client::new(), &server.uri(), Some("sk-x".into()));
    let got = Mutex::new(String::new());
    let cancel = CancellationToken::new();
    let end = c
        .chat_stream(&req("gpt"), &cancel, |content, _| {
            got.lock().push_str(content)
        })
        .await;
    assert_eq!(&*got.lock(), "Bonjour a toi");
    match end {
        ChatEnd::Done { stats, done_reason } => {
            assert_eq!(done_reason.as_deref(), Some("stop"));
            assert_eq!(stats.prompt_tokens, 5);
            assert_eq!(stats.eval_tokens, 3);
        }
        ChatEnd::Error(e) => panic!("attendu Done, recu {e:?}"),
    }
}

#[tokio::test]
async fn openai_list_models() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
            "data": [{ "id": "gpt-4o" }, { "id": "llama3" }]
        })))
        .mount(&server)
        .await;
    let c = openai::OpenAiClient::new(reqwest::Client::new(), &server.uri(), None);
    let models = c.list_models(&CancellationToken::new()).await.unwrap();
    let names: Vec<_> = models.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["gpt-4o", "llama3"]);
}

#[tokio::test]
async fn openai_http_error_maps_to_restricted() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .respond_with(ResponseTemplate::new(401).set_body_string("clef invalide"))
        .mount(&server)
        .await;
    let c = openai::OpenAiClient::new(reqwest::Client::new(), &server.uri(), Some("bad".into()));
    let end = c
        .chat_stream(&req("gpt"), &CancellationToken::new(), |_, _| {})
        .await;
    match end {
        ChatEnd::Error(e) => assert_eq!(e.code, ErrorCode::Restricted),
        ChatEnd::Done { .. } => panic!("attendu une erreur 401"),
    }
}

#[tokio::test]
async fn anthropic_chat_stream() {
    let server = MockServer::start().await;
    let body = concat!(
        "event: message_start\n",
        "data: {\"type\":\"message_start\",\"message\":{\"usage\":{\"input_tokens\":9}}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"Salut \"}}\n\n",
        "event: content_block_delta\n",
        "data: {\"type\":\"content_block_delta\",\"delta\":{\"type\":\"text_delta\",\"text\":\"a toi\"}}\n\n",
        "event: message_delta\n",
        "data: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":4}}\n\n",
        "event: message_stop\n",
        "data: {\"type\":\"message_stop\"}\n\n",
    );
    Mock::given(method("POST"))
        .and(path("/v1/messages"))
        .respond_with(sse(body))
        .mount(&server)
        .await;
    let c = anthropic::AnthropicClient::new(
        reqwest::Client::new(),
        &server.uri(),
        Some("sk-ant".into()),
    );
    let got = Mutex::new(String::new());
    let end = c
        .chat_stream(&req("claude"), &CancellationToken::new(), |content, _| {
            got.lock().push_str(content)
        })
        .await;
    assert_eq!(&*got.lock(), "Salut a toi");
    match end {
        ChatEnd::Done { stats, done_reason } => {
            assert_eq!(done_reason.as_deref(), Some("end_turn"));
            assert_eq!(stats.prompt_tokens, 9);
            assert_eq!(stats.eval_tokens, 4);
        }
        ChatEnd::Error(e) => panic!("attendu Done, recu {e:?}"),
    }
}

#[tokio::test]
async fn remote_client_rejects_ollama() {
    let cfg = ProviderConfig {
        id: "o".into(),
        kind: ProviderKind::Ollama,
        label: "Ollama".into(),
        base_url: "http://127.0.0.1:11434".into(),
        enabled: true,
        default_model: None,
    };
    match RemoteClient::from_config(reqwest::Client::new(), &cfg, None) {
        Err(e) => assert_eq!(e.code, ErrorCode::InvalidArgument),
        Ok(_) => panic!("Ollama ne doit pas etre construit comme client distant"),
    }
}
