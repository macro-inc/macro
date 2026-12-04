//! What a brain may ask a provider for, per provider: the closed model list
//! and the request fields that would spend outside the meter or reach
//! state that is not the caller's.

use serde_json::{Map, Value};

use super::models::{BrainModel, Provider};
use super::rejection::{Rejection, RejectionKind};

#[cfg(test)]
mod test;

/// The provider API operation a request runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// OpenAI `POST /v1/responses`.
    Responses,
    /// Gemini `models/{model}:generateContent`: one JSON answer.
    GenerateContent,
    /// Gemini `models/{model}:streamGenerateContent?alt=sse`: an SSE stream.
    StreamGenerateContent,
}

/// Where a request came in: the route and what its path and query said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// `/brain/openai/v1/responses`.
    OpenaiResponses,
    /// `/brain/google/v1beta/models/{call}`, where `call` is
    /// `{model}:{method}`, with the request's query.
    Google {
        /// The path's last segment, `{model}:{method}`.
        call: String,
        /// The query, without its `?`.
        query: Option<String>,
    },
}

impl Target {
    /// The provider the route forwards to.
    pub fn provider(&self) -> Provider {
        match self {
            Self::OpenaiResponses => Provider::Openai,
            Self::Google { .. } => Provider::Google,
        }
    }
}

/// A request held to the gateway's policy, ready to go on.
#[derive(Debug, Clone, PartialEq)]
pub struct Checked {
    /// The model it runs on.
    pub model: BrainModel,
    /// The operation.
    pub operation: Operation,
    /// The body as it will be sent.
    pub body: Map<String, Value>,
    /// Whether the answer streams.
    pub streaming: bool,
}

/// OpenAI Responses fields that read or write state on Macro's OpenAI
/// account (another caller's stored responses, conversations or prompts),
/// or run outside the request: refused.
const OPENAI_REFUSED_FIELDS: &[&str] = &["previous_response_id", "conversation", "prompt"];
/// The one OpenAI tool kind a brain may declare: its own functions. Hosted
/// tools (web search, file search, code interpreter, ...) bill outside the
/// token meter.
const OPENAI_FUNCTION_TOOL: &str = "function";
/// An input item OpenAI resolves from a stored response.
const OPENAI_ITEM_REFERENCE: &str = "item_reference";
const ITEM_REFERENCE_REFUSAL: &str = "item references are not available; send each item whole";
/// A reasoning input item, resolved by id unless it carries its content.
const OPENAI_REASONING_ITEM: &str = "reasoning";
/// A file uploaded to Macro's OpenAI account.
const OPENAI_FILE_ID: &str = "file_id";
/// The tier every OpenAI call runs at, so its price is known.
const OPENAI_SERVICE_TIER: &str = "default";
/// Tiers a caller may name, all served at [`OPENAI_SERVICE_TIER`].
const OPENAI_STANDARD_TIERS: &[&str] = &["auto", "default"];
/// The one Gemini tool kind a brain may declare: its own functions. Google
/// Search, code execution, URL context and the rest bill outside the token
/// meter.
const GEMINI_FUNCTION_TOOLS: &str = "functionDeclarations";
/// Inline media any Gemini call may carry.
const GEMINI_IMAGE_MIME: &str = "image/";
/// Inline media only a model that bills audio as text may carry.
const GEMINI_AUDIO_MIME: &str = "audio/";
/// The one query a Gemini call takes: a stream as server-sent events.
const GEMINI_SSE_QUERY: &str = "alt=sse";

/// Hold `body`, sent to `target`, to the gateway's policy. `allowed` names
/// the models the gateway serves, for the refusal when `model` is another.
pub fn check(
    target: &Target,
    body: &[u8],
    allowed: impl Fn(BrainModel) -> bool,
) -> Result<Checked, Rejection> {
    let body: Map<String, Value> = serde_json::from_slice(body)
        .map_err(|_| Rejection::invalid("request body must be a JSON object"))?;
    match target {
        Target::OpenaiResponses => openai_responses(body, &allowed),
        Target::Google { call, query } => gemini(call, query.as_deref(), body, &allowed),
    }
}

fn allowed_ids(provider: Provider, allowed: &impl Fn(BrainModel) -> bool) -> Vec<String> {
    <BrainModel as strum::IntoEnumIterator>::iter()
        .filter(|model| model.provider() == provider && allowed(*model))
        .map(|model| model.wire_id().to_owned())
        .collect()
}

fn model(
    provider: Provider,
    requested: &str,
    allowed: &impl Fn(BrainModel) -> bool,
) -> Result<BrainModel, Rejection> {
    BrainModel::parse(provider, requested)
        .filter(|model| allowed(*model))
        .ok_or_else(|| Rejection::model_not_allowed(requested, &allowed_ids(provider, allowed)))
}

fn set(field: &Value) -> bool {
    !field.is_null()
}

fn openai_responses(
    mut body: Map<String, Value>,
    allowed: &impl Fn(BrainModel) -> bool,
) -> Result<Checked, Rejection> {
    let requested = body
        .get("model")
        .and_then(Value::as_str)
        .ok_or(Rejection::invalid("request body must name a `model`"))?;
    let model = model(Provider::Openai, requested, allowed)?;

    if body
        .get("background")
        .is_some_and(|value| value != &Value::Bool(false) && set(value))
    {
        return Err(Rejection::invalid("background responses are not available"));
    }
    if OPENAI_REFUSED_FIELDS
        .iter()
        .any(|field| body.get(*field).is_some_and(set))
    {
        return Err(Rejection::invalid(
            "send the whole conversation in `input`: stored responses, conversations and prompts are not available",
        ));
    }
    if let Some(Value::Array(items)) = body.get("input") {
        openai_input(items)?;
    }
    if let Some(tools) = body.get("tools") {
        openai_function_tools(tools)?;
    }
    match body.get("service_tier") {
        None | Some(Value::Null) => {}
        Some(Value::String(tier)) if OPENAI_STANDARD_TIERS.contains(&tier.as_str()) => {}
        Some(_) => {
            return Err(Rejection::invalid(
                "only the default service tier is available",
            ));
        }
    }
    body.insert("service_tier".to_owned(), Value::from(OPENAI_SERVICE_TIER));
    // Nothing is kept on Macro's account for anyone to read back.
    body.insert("store".to_owned(), Value::Bool(false));

    let streaming = match body.get("stream") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(stream)) => *stream,
        Some(_) => return Err(Rejection::invalid("`stream` must be a boolean")),
    };
    Ok(Checked {
        model,
        operation: Operation::Responses,
        body,
        streaming,
    })
}

/// Refuse a `tools` list that declares anything but the brain's own
/// functions, wherever it is declared.
fn openai_function_tools(tools: &Value) -> Result<(), Rejection> {
    if !set(tools) {
        return Ok(());
    }
    let tools = tools
        .as_array()
        .ok_or(Rejection::invalid("`tools` must be an array"))?;
    if tools
        .iter()
        .any(|tool| tool.get("type").and_then(Value::as_str) != Some(OPENAI_FUNCTION_TOOL))
    {
        return Err(Rejection::invalid(
            "only `function` tools are available; hosted tools are not",
        ));
    }
    Ok(())
}

fn gemini(
    call: &str,
    query: Option<&str>,
    body: Map<String, Value>,
    allowed: &impl Fn(BrainModel) -> bool,
) -> Result<Checked, Rejection> {
    let (_, requested, method) = lazy_regex::regex_captures!(
        r"^([a-z0-9.-]+):(generateContent|streamGenerateContent)$",
        call
    )
    .ok_or(Rejection::new(
        RejectionKind::UnsupportedEndpoint,
        "Macro's Gemini gateway serves only models/{model}:generateContent and :streamGenerateContent",
    ))?;
    let operation = if method == "streamGenerateContent" {
        Operation::StreamGenerateContent
    } else {
        Operation::GenerateContent
    };
    // Macro's paid keys are the only credential: a key in the URL (a free
    // tier one, say) is refused, never forwarded.
    match (operation, query.filter(|query| !query.is_empty())) {
        (Operation::StreamGenerateContent, Some(GEMINI_SSE_QUERY))
        | (Operation::GenerateContent, None) => {}
        (Operation::StreamGenerateContent, _) => {
            return Err(Rejection::invalid(
                "stream with `?alt=sse` and no other query; send the agent's key as a bearer token",
            ));
        }
        _ => {
            return Err(Rejection::invalid(
                "send no query; send the agent's key as a bearer token",
            ));
        }
    }
    let model = model(Provider::Google, requested, allowed)?;

    // Google's JSON takes each field in camelCase or as its proto name.
    let body = Value::Object(body);
    if gemini_field(&body, "cachedContent", "cached_content").is_some_and(set) {
        return Err(Rejection::invalid(
            "explicit cached content is not available; Gemini caches the prompt's prefix itself",
        ));
    }
    if let Some(tools) = body.get("tools").filter(|tools| set(tools)) {
        let tools = tools
            .as_array()
            .ok_or(Rejection::invalid("`tools` must be an array"))?;
        let only_functions = tools.iter().all(|tool| {
            tool.as_object()
                .is_some_and(|tool| tool.keys().all(|kind| kind == GEMINI_FUNCTION_TOOLS))
        });
        if !only_functions {
            return Err(Rejection::invalid(
                "only `functionDeclarations` tools are available; Google's own tools are not",
            ));
        }
    }
    let config = gemini_field(&body, "generationConfig", "generation_config");
    match config.and_then(|config| gemini_field(config, "candidateCount", "candidate_count")) {
        None | Some(Value::Null) => {}
        Some(count) if count.as_u64() == Some(1) => {}
        Some(_) => return Err(Rejection::invalid("`candidateCount` must be 1")),
    }
    // The product never shows Neon's thoughts; neither does a brain.
    let thoughts = config
        .and_then(|config| gemini_field(config, "thinkingConfig", "thinking_config"))
        .and_then(|thinking| gemini_field(thinking, "includeThoughts", "include_thoughts"));
    if model.keeps_thoughts_private()
        && thoughts.is_some_and(|include| include == &Value::Bool(true))
    {
        return Err(Rejection::invalid(
            "this model's thoughts are not available; leave `includeThoughts` off",
        ));
    }
    if let Some(Value::Array(contents)) = body.get("contents") {
        gemini_parts(contents, model)?;
    }
    let Value::Object(body) = body else {
        return Err(Rejection::invalid("request body must be a JSON object"));
    };
    Ok(Checked {
        model,
        streaming: operation == Operation::StreamGenerateContent,
        operation,
        body,
    })
}

/// `object`'s field, by its camelCase name or its proto name.
fn gemini_field<'body>(object: &'body Value, camel: &str, proto: &str) -> Option<&'body Value> {
    let object = object.as_object()?;
    object.get(camel).or_else(|| object.get(proto))
}

/// Refuse parts Gemini would read from files uploaded to Macro's Google
/// project, and inline media other than images and, for a model that bills
/// audio as text, audio: other media bill at rates the token meter doesn't
/// know.
fn gemini_parts(contents: &[Value], model: BrainModel) -> Result<(), Rejection> {
    let parts = contents
        .iter()
        .filter_map(|content| content.get("parts").and_then(Value::as_array))
        .flatten();
    for part in parts {
        if gemini_field(part, "fileData", "file_data").is_some_and(set) {
            return Err(Rejection::invalid(
                "uploaded files (`fileData`) are not available; send the content inline",
            ));
        }
        let inline = gemini_field(part, "inlineData", "inline_data").filter(|inline| set(inline));
        if let Some(inline) = inline {
            let mime = gemini_field(inline, "mimeType", "mime_type").and_then(Value::as_str);
            let metered = mime.is_some_and(|mime| {
                mime.starts_with(GEMINI_IMAGE_MIME)
                    || (model.bills_audio_as_text() && mime.starts_with(GEMINI_AUDIO_MIME))
            });
            if !metered {
                return Err(Rejection::invalid(
                    "only images (and audio, on a model that bills it as text) may go inline; other media bill at rates the gateway does not meter",
                ));
            }
        }
    }
    Ok(())
}

/// Refuse input items OpenAI would resolve from state stored on Macro's
/// account rather than from the request: a reference to a stored item
/// (named, or an untyped item that is not a message), a reasoning item
/// without its encrypted content (OpenAI looks it up by id), and any
/// uploaded file (`file_id`), anywhere in the input. Tools an input item
/// adds are held to the same rule as the request's own.
fn openai_input(items: &[Value]) -> Result<(), Rejection> {
    for item in items {
        if let Some(tools) = item.get("tools") {
            openai_function_tools(tools)?;
        }
        let untyped_reference = item.get("type").is_none_or(Value::is_null)
            && item.get("role").is_none_or(Value::is_null);
        match item.get("type").and_then(Value::as_str) {
            Some(OPENAI_ITEM_REFERENCE) => return Err(Rejection::invalid(ITEM_REFERENCE_REFUSAL)),
            _ if untyped_reference => return Err(Rejection::invalid(ITEM_REFERENCE_REFUSAL)),
            Some(OPENAI_REASONING_ITEM)
                if item
                    .get("encrypted_content")
                    .and_then(Value::as_str)
                    .is_none_or(str::is_empty) =>
            {
                return Err(Rejection::invalid(
                    "a reasoning item needs its `encrypted_content`: nothing is stored to look it up by id",
                ));
            }
            _ => {}
        }
        if names_a_file(item) {
            return Err(Rejection::invalid(
                "uploaded files (`file_id`) are not available; send the content inline",
            ));
        }
    }
    Ok(())
}

fn names_a_file(value: &Value) -> bool {
    match value {
        Value::Object(object) => object
            .iter()
            .any(|(key, value)| (key == OPENAI_FILE_ID && set(value)) || names_a_file(value)),
        Value::Array(values) => values.iter().any(names_a_file),
        _ => false,
    }
}

/// Whether `body` offers the model tools: only a request that does is an
/// agent's main loop, which takes screen notices.
pub fn offers_tools(body: &Map<String, Value>) -> bool {
    body.get("tools")
        .and_then(Value::as_array)
        .is_some_and(|tools| !tools.is_empty())
}
