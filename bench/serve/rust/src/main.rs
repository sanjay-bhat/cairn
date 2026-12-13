//! Benchmark: the same service as `service.crn`, in Rust as a Rust service is deployed:
//! axum on tokio's multi-thread runtime, serde for the JSON, built natively.

use axum::extract::rejection::JsonRejection;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Turn {
    role: String,
    text: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ask {
    user: String,
    question: String,
    history: Vec<Turn>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply {
    answer: String,
    cites: Vec<i32>,
    tokens: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Answer {
    user: String,
    answer: String,
    cites: Vec<i32>,
    tokens: i32,
    prompt_bytes: usize,
}

/// The prompt a model would get: an instruction, the conversation, then the question.
fn prompt(ask: &Ask) -> String {
    let mut lines = vec!["You answer questions about orders. Be brief.".to_string()];
    for turn in &ask.history {
        lines.push(format!("{}: {}", turn.role, turn.text.trim()));
    }
    lines.push(format!("user ({}): {}", ask.user, ask.question.trim()));
    lines.join("\n")
}

/// The stand-in for a model: the reply's text, as a model would send it.
async fn model(prompt: &str) -> String {
    let mut sum = 7u32;
    for byte in prompt.bytes() {
        sum = (sum * 31 + u32::from(byte)) % 1_000_003;
    }
    let words = prompt.split(' ').count();
    format!(
        "{{\"answer\":\"Order {} has shipped ({words} words read).\",\"cites\":[{},{},{}],\"tokens\":{}}}",
        sum % 9000 + 1000,
        sum % 7,
        sum % 11,
        sum % 13,
        prompt.len() / 4
    )
}

async fn ask(body: Result<Json<Ask>, JsonRejection>) -> Response {
    let Ok(Json(ask)) = body else {
        return (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "invalid" })),
        )
            .into_response();
    };
    let prompt = prompt(&ask);
    let Ok(reply) = serde_json::from_str::<Reply>(&model(&prompt).await) else {
        return StatusCode::BAD_GATEWAY.into_response();
    };
    let answer = Answer {
        user: ask.user,
        answer: reply.answer,
        cites: reply.cites,
        tokens: reply.tokens,
        prompt_bytes: prompt.len(),
    };
    ([(header::CACHE_CONTROL, "no-store")], Json(answer)).into_response()
}

#[tokio::main]
async fn main() {
    let app = Router::new()
        .route("/ask", post(ask))
        .route("/health", get(|| async { "ok" }));
    let port = std::env::var("PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8080u16);
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", port))
        .await
        .expect("the port is free");
    eprintln!(
        "listening on {}",
        listener.local_addr().expect("it is bound").port()
    );
    let stop = async {
        tokio::signal::ctrl_c().await.ok();
    };
    axum::serve(listener, app)
        .with_graceful_shutdown(stop)
        .await
        .expect("it serves");
}
