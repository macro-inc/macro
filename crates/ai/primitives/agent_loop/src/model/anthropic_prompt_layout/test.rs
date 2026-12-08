use super::*;
use std::sync::{Arc, Mutex};

fn shaped(body: Value) -> Result<Option<Value>, PromptLayoutError> {
    shape_body(&serde_json::to_vec(&body).unwrap())
        .map(|shaped| shaped.map(|bytes| serde_json::from_slice(&bytes).unwrap()))
}

#[test]
fn a_body_without_a_layout_is_left_alone() {
    let body = json!({
        "model": "claude-opus-4-8",
        "system": [{"type": "text", "text": "You are Macro.", "cache_control": {"type": "ephemeral"}}],
        "messages": [{"role": "user", "content": [{"type": "text", "text": "hi"}]}],
    });
    assert_eq!(shaped(body), Ok(None));
    assert_eq!(shape_body(b"not json"), Ok(None));
}

#[test]
fn shared_system_block_gets_its_own_breakpoint() {
    let body = json!({
        "system": [
            {"type": "text", "text": "You are Macro."},
            {"type": "text", "text": "<session_instructions>Task A</session_instructions>", "cache_control": {"type": "ephemeral"}},
        ],
        "messages": [{"role": "user", "content": [{"type": "text", "text": "hi"}]}],
        "cache_control": {"type": "ephemeral"},
        "macro_prompt_layout": {"cache_shared_system": true},
    });
    assert_eq!(
        shaped(body),
        Ok(Some(json!({
            "system": [
                {"type": "text", "text": "You are Macro.", "cache_control": {"type": "ephemeral"}},
                {"type": "text", "text": "<session_instructions>Task A</session_instructions>", "cache_control": {"type": "ephemeral"}},
            ],
            "messages": [{"role": "user", "content": [{"type": "text", "text": "hi"}]}],
            "cache_control": {"type": "ephemeral"},
        })))
    );
}

#[test]
fn shared_system_needs_exactly_two_blocks_the_first_unmarked() {
    let layout = json!({"cache_shared_system": true});
    for system in [
        json!([{"type": "text", "text": "You are Macro."}]),
        json!([
            {"type": "text", "text": "You are Macro.", "cache_control": {"type": "ephemeral"}},
            {"type": "text", "text": "Task A"},
        ]),
        json!([
            {"type": "text", "text": "You are Macro."},
            {"type": "text", "text": "Task A"},
            {"type": "text", "text": "Memory"},
        ]),
    ] {
        let body = json!({"system": system, "messages": [], "macro_prompt_layout": layout});
        assert_eq!(shaped(body), Err(PromptLayoutError::SharedSystem));
    }
}

#[test]
fn a_layout_cannot_exceed_four_breakpoints() {
    let body = json!({
        "tools": [
            {"name": "A", "input_schema": {"type": "object"}, "cache_control": {"type": "ephemeral"}},
            {"name": "B", "input_schema": {"type": "object", "properties": {"cache_control": {"type": "string"}}}, "cache_control": {"type": "ephemeral"}},
        ],
        "system": [
            {"type": "text", "text": "You are Macro."},
            {"type": "text", "text": "Task A", "cache_control": {"type": "ephemeral"}},
        ],
        "messages": [],
        "cache_control": {"type": "ephemeral"},
        "macro_prompt_layout": {"cache_shared_system": true},
    });
    assert_eq!(shaped(body), Err(PromptLayoutError::Breakpoints(5)));
}

#[test]
fn a_malformed_layout_fails() {
    let body = json!({"messages": [], "macro_prompt_layout": {"cache_shared_system": "yes"}});
    assert!(matches!(shaped(body), Err(PromptLayoutError::Malformed(_))));
}

type RecordedRequests = Arc<Mutex<Vec<(Option<String>, Bytes)>>>;

/// Records what reaches the transport under the layout adapter.
#[derive(Clone, Debug, Default)]
struct Recording(RecordedRequests);

impl HttpClientExt for Recording {
    fn send<T, U>(
        &self,
        request: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        T: Into<Bytes> + Send,
        U: From<Bytes> + Send + 'static,
    {
        let length = request
            .headers()
            .get("content-length")
            .map(|length| length.to_str().unwrap().to_owned());
        self.0
            .lock()
            .unwrap()
            .push((length, request.into_body().into()));
        std::future::ready(Err(http_client::Error::StreamEnded))
    }

    fn send_multipart<U>(
        &self,
        _: Request<MultipartForm>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        U: From<Bytes> + Send + 'static,
    {
        std::future::ready(Err(http_client::Error::StreamEnded))
    }

    async fn send_streaming<T>(&self, request: Request<T>) -> http_client::Result<StreamingResponse>
    where
        T: Into<Bytes> + Send,
    {
        let _ = self.send::<T, Bytes>(request).await;
        Err(http_client::Error::StreamEnded)
    }
}

#[tokio::test]
async fn the_adapter_forwards_plain_bodies_byte_for_byte_and_fails_bad_layouts() {
    let recording = Recording::default();
    let layout = AnthropicPromptLayout::new(recording.clone());
    // Key order and spacing a re-serialization would not keep.
    let plain = Bytes::from_static(br#"{"model":"claude-opus-4-8",  "messages":[]}"#);
    let request = Request::builder()
        .header("content-length", plain.len())
        .body(plain.clone())
        .unwrap();
    let _ = layout.send_streaming(request).await;
    assert_eq!(
        recording.0.lock().unwrap()[0],
        (Some(plain.len().to_string()), plain)
    );

    let shaped = Bytes::from(
        json!({
            "system": [{"type": "text", "text": "Shared"}, {"type": "text", "text": "Rest"}],
            "messages": [],
            "macro_prompt_layout": {"cache_shared_system": true},
        })
        .to_string(),
    );
    let request = Request::builder()
        .header("content-length", shaped.len())
        .body(shaped)
        .unwrap();
    let _ = layout.send_streaming(request).await;
    let (length, body) = recording.0.lock().unwrap()[1].clone();
    assert_eq!(length, None, "the transport recomputes the changed length");
    assert_eq!(
        serde_json::from_slice::<Value>(&body).unwrap(),
        json!({
            "system": [
                {"type": "text", "text": "Shared", "cache_control": {"type": "ephemeral"}},
                {"type": "text", "text": "Rest"},
            ],
            "messages": [],
        })
    );

    let bad = Bytes::from(
        json!({"messages": [], "macro_prompt_layout": {"cache_shared_system": true}}).to_string(),
    );
    let Err(error) = layout
        .send_streaming(Request::builder().body(bad).unwrap())
        .await
    else {
        panic!("a layout that cannot be applied must fail the request");
    };
    assert_eq!(
        error.to_string(),
        http_client::Error::Instance(PromptLayoutError::SharedSystem.into()).to_string()
    );
    assert_eq!(
        recording.0.lock().unwrap().len(),
        2,
        "a bad layout is never sent"
    );
}
