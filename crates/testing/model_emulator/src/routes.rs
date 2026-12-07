//! The HTTP surface: Gemini's GenerateContent API and `/_emulator/`.

use std::convert::Infallible;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use futures::{StreamExt, stream};
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::{ModelEmulator, Pacing, ReceivedRequest, Reply, Script, ScriptName, ToolCall};

/// The method a GenerateContent path ends in, after the model and a colon.
const STREAM: &str = "streamGenerateContent";
const AT_ONCE: &str = "generateContent";

pub(crate) fn router() -> Router<ModelEmulator> {
    Router::new()
        .route("/v1beta/models/{call}", post(generate_content))
        .route(
            "/_emulator/scripts/{name}",
            put(set_script).delete(remove_script),
        )
        .route(
            "/_emulator/requests",
            get(list_requests).delete(clear_requests),
        )
}

/// `POST /v1beta/models/<model>:<method>`: the reply as one complete
/// response, alone or as the only event of a stream; a reply with
/// [`Pacing`] streams its text over several events.
async fn generate_content(
    State(emulator): State<ModelEmulator>,
    Path(call): Path<String>,
    Json(body): Json<Value>,
) -> Response {
    let Some((model, method)) = call.rsplit_once(':') else {
        return StatusCode::NOT_FOUND.into_response();
    };
    if method != STREAM && method != AT_ONCE {
        return StatusCode::NOT_FOUND.into_response();
    }

    let reply = emulator.answer(model.to_owned(), body);
    if method == AT_ONCE {
        return Json(response(model, reply.text, reply.calls, true)).into_response();
    }

    let Some(pacing) = reply.stream else {
        let response = response(model, reply.text, reply.calls, true);
        return (
            [(header::CONTENT_TYPE, "text/event-stream")],
            format!("data: {response}\n\n"),
        )
            .into_response();
    };
    paced_stream(model, reply, pacing)
}

/// The reply's text cut into `pacing.chunks` events, `pacing.interval_ms`
/// apart; the last event carries the tool calls and the finish reason.
fn paced_stream(model: &str, reply: Reply, pacing: Pacing) -> Response {
    let pieces = pieces(
        reply.text.as_deref().unwrap_or_default(),
        pacing.chunks.get(),
    );
    let last = pieces.len() - 1;
    let mut calls = reply.calls;
    let events: Vec<String> = pieces
        .into_iter()
        .enumerate()
        .map(|(index, piece)| {
            let finished = index == last;
            let piece_calls = if finished {
                std::mem::take(&mut calls)
            } else {
                Vec::new()
            };
            let event = response(model, Some(piece), piece_calls, finished);
            format!("data: {event}\n\n")
        })
        .collect();

    let interval = Duration::from_millis(pacing.interval_ms);
    let body =
        stream::iter(events.into_iter().enumerate()).then(move |(index, event)| async move {
            if index > 0 {
                tokio::time::sleep(interval).await;
            }
            Ok::<_, Infallible>(event)
        });
    (
        [(header::CONTENT_TYPE, "text/event-stream")],
        Body::from_stream(body),
    )
        .into_response()
}

/// `text` cut at character boundaries into `count` pieces of about equal
/// length (fewer when the text is shorter), never none.
fn pieces(text: &str, count: usize) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let size = chars.len().div_ceil(count).max(1);
    let pieces: Vec<String> = chars
        .chunks(size)
        .map(|piece| piece.iter().collect())
        .collect();
    if pieces.is_empty() {
        return vec![String::new()];
    }
    pieces
}

/// A GenerateContent response carrying text and tool calls; `finished`
/// marks the last one of a reply. The token counts are made up, and add up,
/// so a caller that meters usage accepts them.
fn response(model: &str, text: Option<String>, calls: Vec<ToolCall>, finished: bool) -> Value {
    let text = text.into_iter().map(|text| json!({ "text": text }));
    let calls = calls.into_iter().map(|call| {
        json!({
            "functionCall": {
                "id": format!("call-{}", Uuid::now_v7()),
                "name": call.name,
                "args": call.args,
            }
        })
    });

    let mut candidate = json!({
        "content": { "role": "model", "parts": text.chain(calls).collect::<Vec<_>>() },
        "index": 0,
    });
    if finished {
        candidate["finishReason"] = json!("STOP");
    }
    json!({
        "candidates": [candidate],
        "usageMetadata": {
            "promptTokenCount": 2,
            "candidatesTokenCount": 1,
            "totalTokenCount": 3,
        },
        "modelVersion": model,
        "responseId": Uuid::now_v7().to_string(),
    })
}

async fn set_script(
    State(emulator): State<ModelEmulator>,
    Path(name): Path<ScriptName>,
    Json(script): Json<Script>,
) -> Response {
    match emulator.set_script(name, script) {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(error) => (StatusCode::BAD_REQUEST, error.to_string()).into_response(),
    }
}

async fn remove_script(
    State(emulator): State<ModelEmulator>,
    Path(name): Path<ScriptName>,
) -> StatusCode {
    emulator.remove_script(&name);
    StatusCode::NO_CONTENT
}

#[derive(Deserialize)]
struct RequestFilter {
    script: Option<ScriptName>,
}

async fn list_requests(
    State(emulator): State<ModelEmulator>,
    Query(filter): Query<RequestFilter>,
) -> Json<Vec<ReceivedRequest>> {
    Json(emulator.requests(filter.script.as_ref()))
}

async fn clear_requests(State(emulator): State<ModelEmulator>) -> StatusCode {
    emulator.clear_requests();
    StatusCode::NO_CONTENT
}
