//! The Anthropic prompt-cache shape rig 0.41 cannot express, applied to the
//! serialized request just before it leaves for the API: a cache breakpoint on
//! the *first* of two system blocks, so the part of the system prompt every
//! session of an agent shares is cached apart from the per-session rest. Rig
//! only marks the last system block.
//!
//! The request planner ([`super::anthropic::LaidOutModel`]) declares what to
//! do in a [`PromptLayout`] under [`PROMPT_LAYOUT_KEY`]. This adapter applies
//! it and strips it. A body without the key is sent byte for byte. A body
//! whose shape does not match its layout fails the request: a layout that
//! cannot be applied is a bug, not a request to send as it is.

use bytes::Bytes;
use rig_core::http_client::{
    self, HttpClientExt, LazyBody, MultipartForm, Request, Response, StreamingResponse,
};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

#[cfg(test)]
mod test;

/// Where the request planner puts its [`PromptLayout`] in the request body.
pub(crate) const PROMPT_LAYOUT_KEY: &str = "macro_prompt_layout";

/// Anthropic's limit on `cache_control` markers per request, the top-level
/// automatic one included.
const MAX_CACHE_BREAKPOINTS: usize = 4;

/// What to change in one request body.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct PromptLayout {
    /// Mark the first of exactly two system blocks as a cache breakpoint.
    pub(crate) cache_shared_system: bool,
}

/// Why a declared layout could not be applied.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub(crate) enum PromptLayoutError {
    #[error("prompt layout is malformed: {0}")]
    Malformed(String),
    #[error("expected exactly two system blocks, the first without a breakpoint")]
    SharedSystem,
    #[error("{0} cache breakpoints exceed Anthropic's limit of {MAX_CACHE_BREAKPOINTS}")]
    Breakpoints(usize),
}

/// Applies the [`PromptLayout`] a body declares, then forwards it to `inner`.
#[derive(Debug, Clone, Default)]
pub struct AnthropicPromptLayout<H> {
    inner: H,
}

impl<H> AnthropicPromptLayout<H> {
    /// Shape requests on their way to `inner`.
    pub fn new(inner: H) -> Self {
        Self { inner }
    }
}

impl<H: HttpClientExt + Clone + 'static> HttpClientExt for AnthropicPromptLayout<H> {
    fn send<T, U>(
        &self,
        request: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        T: Into<Bytes> + Send,
        U: From<Bytes> + Send + 'static,
    {
        let shaped = shape_request(request.map(Into::into));
        let inner = self.inner.clone();
        async move { inner.send(shaped?).await }
    }

    fn send_multipart<U>(
        &self,
        request: Request<MultipartForm>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        U: From<Bytes> + Send + 'static,
    {
        self.inner.send_multipart(request)
    }

    async fn send_streaming<T>(&self, request: Request<T>) -> http_client::Result<StreamingResponse>
    where
        T: Into<Bytes> + Send,
    {
        self.inner
            .send_streaming(shape_request(request.map(Into::into))?)
            .await
    }
}

fn shape_request(request: Request<Bytes>) -> http_client::Result<Request<Bytes>> {
    let (mut parts, body) = request.into_parts();
    let Some(shaped) =
        shape_body(&body).map_err(|error| http_client::Error::Instance(error.into()))?
    else {
        return Ok(Request::from_parts(parts, body));
    };
    // The body changed length; let the transport compute it.
    parts.headers.remove("content-length");
    Ok(Request::from_parts(parts, shaped))
}

/// The body with its layout applied, or `None` when it declares none.
fn shape_body(body: &[u8]) -> Result<Option<Bytes>, PromptLayoutError> {
    let Ok(Value::Object(mut body)) = serde_json::from_slice::<Value>(body) else {
        return Ok(None);
    };
    let Some(layout) = body.remove(PROMPT_LAYOUT_KEY) else {
        return Ok(None);
    };
    let layout: PromptLayout = serde_json::from_value(layout)
        .map_err(|error| PromptLayoutError::Malformed(error.to_string()))?;
    apply(&mut body, &layout)?;
    let body = serde_json::to_vec(&body)
        .map_err(|error| PromptLayoutError::Malformed(error.to_string()))?;
    Ok(Some(Bytes::from(body)))
}

fn apply(body: &mut Map<String, Value>, layout: &PromptLayout) -> Result<(), PromptLayoutError> {
    if layout.cache_shared_system {
        cache_shared_system(body)?;
    }
    let breakpoints = count_breakpoints(body);
    if breakpoints > MAX_CACHE_BREAKPOINTS {
        return Err(PromptLayoutError::Breakpoints(breakpoints));
    }
    Ok(())
}

fn cache_shared_system(body: &mut Map<String, Value>) -> Result<(), PromptLayoutError> {
    let Some(Value::Array(system)) = body.get_mut("system") else {
        return Err(PromptLayoutError::SharedSystem);
    };
    let [Value::Object(shared), Value::Object(_)] = system.as_mut_slice() else {
        return Err(PromptLayoutError::SharedSystem);
    };
    if shared.get("type") != Some(&json!("text")) || shared.contains_key("cache_control") {
        return Err(PromptLayoutError::SharedSystem);
    }
    shared.insert("cache_control".to_owned(), json!({"type": "ephemeral"}));
    Ok(())
}

/// Markers where Anthropic reads them: top level, tools, system blocks and
/// message content blocks.
fn count_breakpoints(body: &Map<String, Value>) -> usize {
    let marked = |value: &Value| {
        value
            .get("cache_control")
            .is_some_and(|marker| !marker.is_null())
    };
    let blocks = |key: &str| {
        body.get(key).and_then(Value::as_array).map_or(0, |blocks| {
            blocks.iter().filter(|block| marked(block)).count()
        })
    };
    let message_blocks = body
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|message| message.get("content")?.as_array())
        .flatten()
        .filter(|block| marked(block))
        .count();
    usize::from(marked(&Value::Object(body.clone())))
        + blocks("tools")
        + blocks("system")
        + message_blocks
}
