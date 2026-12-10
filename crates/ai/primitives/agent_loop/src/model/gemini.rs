use super::gemini_replay::GeminiReplaySession;
use crate::model::types::Model;
use rig_core::completion::{
    CompletionError, CompletionModel, CompletionRequest, CompletionResponse,
};
use rig_core::message::{AssistantContent, Message, UserContent};
use rig_core::streaming::StreamingCompletionResponse;
use rig_core::{
    client::CompletionClient,
    http_client::{HeaderValue, HttpClientExt, Method, Request, Uri},
    providers::gemini,
};
use std::collections::HashMap;
use std::sync::Arc;

/// Routed ID for Gemini 4 Neon on the dedicated Gemini Developer API client.
pub const GEMINI_4_NEON: &str = "google/gemini-4-neon";
/// Routed ID for Gemini 4 Carbon on the dedicated Gemini Developer API client.
pub const GEMINI_4_CARBON: &str = "google/gemini-4-carbon";

/// Whether this model requires a dedicated Gemini 4 client.
pub fn requires_gemini_4_client(model: &str) -> bool {
    matches!(model.trim(), GEMINI_4_NEON | GEMINI_4_CARBON)
}

/// Native Gemini client provisioned for the restricted Gemini 4 catalog.
#[derive(Clone)]
pub struct Gemini4Client {
    http: reqwest::Client,
    key: HeaderValue,
    models: &'static [&'static str],
}

impl Gemini4Client {
    /// Build a metered Developer API client with a separate key for Neon and Carbon.
    pub fn new(api_key: &str, carbon_enabled: bool) -> Result<Self, crate::AgentError> {
        let http = reqwest::Client::builder()
            .retry(reqwest::retry::never())
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| rig_core::http_client::Error::Instance(Box::new(error)))?;
        let models: &'static [&'static str] = if carbon_enabled {
            &[GEMINI_4_NEON, GEMINI_4_CARBON]
        } else {
            &[GEMINI_4_NEON]
        };
        Ok(Self {
            http,
            key: gemini_4_key(api_key)?,
            models,
        })
    }

    pub(crate) fn bind(
        &self,
        replay: GeminiReplaySession,
    ) -> Result<gemini::Client<super::metering_http::MeteredHttpClient>, crate::AgentError> {
        gemini_4_client(
            self.http.clone(),
            self.key.clone(),
            self.models,
            Some(replay),
        )
    }

    /// The models this client is provisioned to serve.
    pub fn models(&self) -> &'static [&'static str] {
        self.models
    }
}

pub(super) fn gemini_4_key(value: &str) -> Result<HeaderValue, crate::AgentError> {
    let mut key = HeaderValue::from_str(value)
        .ok()
        .filter(|key| !key.as_bytes().is_empty())
        .ok_or_else(|| anyhow::anyhow!("invalid Gemini 4 API key"))?;
    key.set_sensitive(true);
    Ok(key)
}

pub(super) fn gemini_4_client<H: HttpClientExt + Clone + 'static>(
    http: H,
    key: HeaderValue,
    models: &'static [&'static str],
    replay: Option<GeminiReplaySession>,
) -> Result<gemini::Client<super::metering_http::MeteredHttpClient<H>>, crate::AgentError> {
    use super::metering::WireProtocol;
    use super::metering_http::MeteredHttpClient;

    // The shared Gemini override may point at a local emulator.
    let base_url = service_urls::GoogleGenerativeAiApiUrl::dev();
    let mut transport =
        MeteredHttpClient::new(http, "google", WireProtocol::Gemini).with_gemini_4_key(key, models);
    if let Some(replay) = replay {
        transport = transport.with_gemini_replay(replay);
    }
    Ok(gemini::Client::builder()
        // Rig puts this literal in the URL. The transport removes it and sends
        // the dedicated credential as a sensitive header.
        .api_key("header")
        .base_url(base_url.as_str())
        .http_client(transport)
        .build()?)
}

pub(super) fn authorize_gemini_4_request<T>(
    request: &mut Request<T>,
    key: &HeaderValue,
    models: &[&str],
) -> Option<()> {
    if request.method() != Method::POST {
        return None;
    }
    let uri = request.uri();
    let origin = service_urls::GoogleGenerativeAiApiUrl::dev();
    let authority = origin.as_str().strip_prefix("https://")?;
    if uri.scheme_str() != Some("https") || uri.authority()?.as_str() != authority {
        return None;
    }
    let (model, operation) = uri
        .path()
        .strip_prefix("/v1beta/models/")?
        .split_once(':')?;
    let id = match model {
        "gemini-4-neon" => GEMINI_4_NEON,
        "gemini-4-carbon" => GEMINI_4_CARBON,
        _ => return None,
    };
    if !models.contains(&id) {
        return None;
    }
    let path_and_query = match (operation, uri.query()) {
        ("streamGenerateContent", Some("alt=sse&key=header")) => {
            format!("{}?alt=sse", uri.path())
        }
        ("generateContent", Some("key=header")) => uri.path().to_owned(),
        _ => return None,
    };
    let mut parts = uri.clone().into_parts();
    parts.path_and_query = Some(path_and_query.parse().ok()?);
    *request.uri_mut() = Uri::from_parts(parts).ok()?;
    request.headers_mut().insert("x-goog-api-key", key.clone());
    Some(())
}

/// A Gemini model bound to the native GenerateContent client that serves it.
///
/// Gemini 3 requires `thought_signature` on function-call parts of the current
/// turn. The OpenAI-compatible Chat Completions adapter drops that field, so
/// Google ids route here rather than through
/// [`super::openai::OpenAiChatCompletionsModel`].
pub struct GeminiModel<'a, H = rig_core::http_client::ReqwestClient> {
    model: Model<'a>,
    client: Arc<gemini::Client<H>>,
}

impl<'a, H: HttpClientExt + Clone + 'static> GeminiModel<'a, H> {
    /// Bind `model` to the client that serves it.
    pub fn new(model: Model<'a>, client: Arc<gemini::Client<H>>) -> Self {
        Self { model, client }
    }

    /// The routed id this model was bound to.
    pub fn model(&self) -> &Model<'a> {
        &self.model
    }

    /// The rig completion model for this id. The id is passed verbatim to the
    /// Gemini API.
    pub fn completion(&self) -> GeminiCompletionModel<H> {
        GeminiCompletionModel(self.client.completion_model(self.model.name().to_string()))
    }

    /// Ask Gemini to include thought summaries so reasoning deltas reach the
    /// stream for models on the shared client. The dedicated Gemini 4 route skips thought summaries
    /// because those can carry private signed content. When `reasoning_effort`
    /// is an explicit level supported by the model, it is sent as
    /// `thinkingLevel`; otherwise thinking uses the provider default.
    ///
    /// Keys are the camelCase names rig deserializes into
    /// `AdditionalParameters`. A snake_case `generation_config` is not that
    /// field: it is left on the body as an unknown key, and rig then skips
    /// `maxOutputTokens` because it only copies `max_tokens` when
    /// `generationConfig` parsed. The request goes out with thinking on, no
    /// output cap, and no streamed thoughts, so the turn sits silent until
    /// the idle timeout.
    pub fn thinking_params(
        &self,
        reasoning_effort: Option<crate::ReasoningEffort>,
    ) -> Option<serde_json::Value> {
        let model_id = self.model.to_string();
        let mut thinking_config = serde_json::json!({
            "includeThoughts": !requires_gemini_4_client(&model_id)
        });
        if let Some(effort) = reasoning_effort.and_then(|effort| effort.explicit_for(&model_id)) {
            thinking_config["thinkingLevel"] = serde_json::json!(effort.as_str());
        }
        Some(serde_json::json!({
            "generationConfig": {
                "thinkingConfig": thinking_config
            }
        }))
    }
}

/// Sends tool schemas through Gemini's native JSON Schema field. Rig's legacy
/// `parameters` conversion recursively inlines references, which overflows the
/// process stack for recursive schemas such as database view filters. It also
/// loses nested nullable unions, producing an invalid empty Gemini `type`.
#[derive(Clone)]
pub struct GeminiCompletionModel<H>(gemini::completion::CompletionModel<H>);

impl<H: HttpClientExt + Clone + 'static> CompletionModel for GeminiCompletionModel<H> {
    type Response = <gemini::completion::CompletionModel<H> as CompletionModel>::Response;
    type StreamingResponse =
        <gemini::completion::CompletionModel<H> as CompletionModel>::StreamingResponse;
    type Client = gemini::Client<H>;

    fn make(client: &Self::Client, model: impl Into<String>) -> Self {
        Self(gemini::completion::CompletionModel::make(client, model))
    }

    async fn completion(
        &self,
        request: CompletionRequest,
    ) -> Result<CompletionResponse<Self::Response>, CompletionError> {
        self.0.completion(prepare_request(request)?).await
    }

    async fn stream(
        &self,
        request: CompletionRequest,
    ) -> Result<StreamingCompletionResponse<Self::StreamingResponse>, CompletionError> {
        let model = request.model.as_deref().unwrap_or(&self.0.model);
        if matches!(
            model.strip_prefix("models/").unwrap_or(model),
            "gemini-4-neon" | "gemini-4-carbon"
        ) && tracing::event_enabled!(target: "rig::streaming", tracing::Level::TRACE)
        {
            return Err(CompletionError::RequestError(
                "Gemini 4 requires provider request tracing to be disabled".into(),
            ));
        }
        self.0.stream(prepare_request(request)?).await
    }
}

/// Rig uses a tool result's `id` as Gemini's functionResponse.name. Persisted
/// history uses that field to pair calls and results for other providers, so
/// restore the actual function name at this provider boundary. Keep call_id and
/// signatures intact; they carry separate provider correlation information.
fn prepare_request(mut request: CompletionRequest) -> Result<CompletionRequest, CompletionError> {
    let mut names = HashMap::new();
    for message in request.chat_history.iter_mut() {
        match message {
            Message::Assistant { content, .. } => {
                for part in content.iter() {
                    if let AssistantContent::ToolCall(call) = part {
                        names.insert(call.id.clone(), call.function.name.clone());
                    }
                }
            }
            Message::User { content } => {
                for part in content.iter_mut() {
                    if let UserContent::ToolResult(result) = part
                        && let Some(name) = names.get(&result.id)
                    {
                        result.id.clone_from(name);
                    }
                }
            }
            Message::System { .. } => {}
        }
    }
    native_tool_schemas(request)
}

fn native_tool_schemas(
    mut request: CompletionRequest,
) -> Result<CompletionRequest, CompletionError> {
    if request.tools.is_empty() {
        return Ok(request);
    }
    let declarations: Vec<_> = request
        .tools
        .drain(..)
        .map(|tool| {
            let mut declaration = serde_json::json!({
                "name": tool.name,
                "description": tool.description,
            });
            if !tool.parameters.is_null() {
                declaration["parametersJsonSchema"] = tool.parameters;
            }
            declaration
        })
        .collect();
    let params = request
        .additional_params
        .get_or_insert_with(|| serde_json::json!({}));
    let object = params.as_object_mut().ok_or_else(|| {
        CompletionError::RequestError("Gemini additional parameters must be an object".into())
    })?;
    let tools = object
        .entry("tools")
        .or_insert_with(|| serde_json::json!([]));
    let tools = tools.as_array_mut().ok_or_else(|| {
        CompletionError::RequestError("Gemini additional tools must be an array".into())
    })?;
    tools.insert(
        0,
        serde_json::json!({ "functionDeclarations": declarations }),
    );
    Ok(request)
}

#[cfg(test)]
mod test;
