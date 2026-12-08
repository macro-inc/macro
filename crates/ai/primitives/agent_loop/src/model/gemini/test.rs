use super::*;
use crate::model::types::Model;
use rig_core::providers::gemini::completion::gemini_api_types::AdditionalParameters;

#[test]
fn thinking_params_ask_for_thought_summaries() {
    for (model, include_thoughts) in [
        ("google/gemini-4-hydrogen", true),
        (GEMINI_4_NEON, false),
        (GEMINI_4_CARBON, false),
    ] {
        let model = Model::try_from(model).expect("routable id");
        let client = gemini::Client::builder()
            .api_key("test-google-key")
            .build()
            .expect("gemini client");
        let gemini = GeminiModel::new(model, Arc::new(client));
        let params = gemini.thinking_params().expect("thinking params");

        // Rig parses this JSON into AdditionalParameters before it builds the
        // GenerateContent body. Snake_case keys do not land in generationConfig,
        // so includeThoughts and the max-token copy both disappear.
        let parsed: AdditionalParameters =
            serde_json::from_value(params).expect("thinking params are gemini additional params");
        let config = parsed
            .generation_config
            .expect("generationConfig is recognized");
        let thinking = config
            .thinking_config
            .expect("thinkingConfig is recognized");
        assert_eq!(thinking.include_thoughts, Some(include_thoughts));
        let leftover = parsed.additional_params.unwrap_or(serde_json::json!({}));
        assert_eq!(
            leftover,
            serde_json::json!({}),
            "unparsed keys would be sent as unknown Gemini fields"
        );
    }
}

use bytes::Bytes;
use futures::StreamExt;
use rig_core::completion::{Message, ToolDefinition};
use rig_core::http_client::{self, LazyBody, MultipartForm, Request, Response, StreamingResponse};
use serde_json::{Value, json};
use std::sync::Mutex;

/// Records the final serialized HTTP body, after Rig's provider conversion.
#[derive(Clone, Default)]
struct CaptureTransport(Arc<Mutex<Vec<(String, Value)>>>);

impl CaptureTransport {
    fn capture<T: Into<Bytes>>(&self, request: Request<T>) {
        let url = request.uri().to_string();
        let body = serde_json::from_slice(&request.into_body().into()).unwrap();
        self.0.lock().unwrap().push((url, body));
    }
}

impl HttpClientExt for CaptureTransport {
    fn send<T, U>(
        &self,
        request: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        T: Into<Bytes> + Send,
        U: From<Bytes> + Send + 'static,
    {
        self.capture(request);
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
        self.capture(request);
        Err(http_client::Error::StreamEnded)
    }
}

// These shapes reproduce QueryDatabase's nullable documented enum and
// SaveDatabaseView's recursive filter, using the same AI schema generator.
#[derive(schemars::JsonSchema)]
#[expect(dead_code, reason = "Only the generated tool schema is exercised")]
#[serde(rename_all = "camelCase")]
/// Query a database.
struct QueryDatabase {
    sql: String,
    display: Option<Display>,
}

#[derive(schemars::JsonSchema)]
#[expect(dead_code, reason = "Only the generated tool schema is exercised")]
#[serde(rename_all = "lowercase")]
enum Display {
    /// Show rows in a table.
    Table,
    /// Show one scalar value.
    Scalar,
}

#[derive(schemars::JsonSchema)]
#[expect(dead_code, reason = "Only the generated tool schema is exercised")]
/// Save a database view.
struct SaveDatabaseView {
    filter: Option<Filter>,
}

#[derive(schemars::JsonSchema)]
#[expect(dead_code, reason = "Only the generated tool schema is exercised")]
enum Filter {
    Equals { column: String, value: String },
    And { filters: Vec<Filter> },
}

fn tool<T: schemars::JsonSchema>() -> ToolDefinition {
    let generated = ai_toolset::schema::generate_validated_input_schema::<T>().unwrap();
    ToolDefinition {
        name: generated.name,
        description: generated.description,
        parameters: generated.schema.to_value(),
    }
}

fn request() -> CompletionRequest {
    CompletionRequest {
        model: Some("gemini-3.8-flash".into()),
        preamble: Some("Answer database questions.".into()),
        chat_history: rig_core::OneOrMany::one(Message::user("Find books")),
        documents: vec![],
        tools: vec![tool::<QueryDatabase>(), tool::<SaveDatabaseView>()],
        temperature: Some(0.2),
        max_tokens: Some(512),
        tool_choice: Some(rig_core::completion::message::ToolChoice::Required),
        additional_params: Some(json!({
            "generationConfig": {"thinkingConfig": {"includeThoughts": true}},
            "tools": [{"googleSearch": {}}],
            "safetySettings": [{"category": "HARM_CATEGORY_HARASSMENT", "threshold": "BLOCK_ONLY_HIGH"}]
        })),
        output_schema: Some(schemars::schema_for!(String)),
        record_telemetry_content: false,
    }
}

async fn assert_native_wire_body(streaming: bool) {
    let transport = CaptureTransport::default();
    let client = gemini::Client::builder()
        .api_key("test-google-key")
        .http_client(transport.clone())
        .build()
        .unwrap();
    let model = GeminiModel::new(
        Model::try_from("google/gemini-3.8-flash").unwrap(),
        Arc::new(client),
    );
    let request = request();
    let tools = request.tools.clone();
    // Guard the fixture: nullable documented enums and recursive references
    // must survive generation, otherwise these tests would miss the regressions.
    assert_eq!(
        tools[0].parameters["properties"]["display"]["anyOf"],
        json!([
            {"description": "Show rows in a table.", "type": "string", "const": "table"},
            {"description": "Show one scalar value.", "type": "string", "const": "scalar"},
            {"type": "null"}
        ])
    );
    assert!(tools[1].parameters.to_string().contains("$ref"));
    if streaming {
        let mut response = model.completion().stream(request).await.unwrap();
        // Rig starts its HTTP request lazily on the first stream poll.
        let _ = response.next().await;
    } else {
        assert!(model.completion().completion(request).await.is_err());
    }
    let captured = transport.0.lock().unwrap();
    assert_eq!(captured.len(), 1, "request must reach the HTTP boundary");
    let (url, body) = &captured[0];
    assert!(url.contains(if streaming {
        "streamGenerateContent"
    } else {
        ":generateContent"
    }));
    let declarations = body["tools"][0]["functionDeclarations"].as_array().unwrap();
    assert_eq!(declarations.len(), tools.len());
    for (declaration, tool) in declarations.iter().zip(tools) {
        assert_eq!(declaration["name"], tool.name);
        assert_eq!(declaration["description"], tool.description);
        assert_eq!(declaration["parametersJsonSchema"], tool.parameters);
        assert!(declaration.get("parameters").is_none());
    }
    assert_eq!(body["tools"][1], json!({"googleSearch": {}}));
    assert_eq!(
        body["generationConfig"]["thinkingConfig"]["includeThoughts"],
        true
    );
    assert_eq!(body["generationConfig"]["maxOutputTokens"], 512);
    assert_eq!(body["generationConfig"]["temperature"], 0.2);
    assert_eq!(
        body["generationConfig"]["responseMimeType"],
        "application/json"
    );
    assert_eq!(
        body["generationConfig"]["responseJsonSchema"],
        schemars::schema_for!(String).to_value()
    );
    assert_eq!(body["toolConfig"]["functionCallingConfig"]["mode"], "ANY");
    assert_eq!(body["safetySettings"][0]["threshold"], "BLOCK_ONLY_HIGH");
    assert_eq!(
        body["systemInstruction"]["parts"][0]["text"],
        "Answer database questions."
    );
    assert_eq!(body["contents"][0]["parts"][0]["text"], "Find books");
}

#[tokio::test]
async fn completion_preserves_native_schemas_and_request_settings() {
    assert_native_wire_body(false).await;
}

#[tokio::test]
async fn stream_preserves_native_schemas_and_request_settings() {
    assert_native_wire_body(true).await;
}

#[test]
fn requests_without_function_tools_are_unchanged() {
    let mut request = request();
    request.tools.clear();
    let original = serde_json::to_value(&request).unwrap();
    assert_eq!(
        serde_json::to_value(native_tool_schemas(request).unwrap()).unwrap(),
        original
    );
}

#[test]
fn native_tools_work_without_additional_parameters_and_omit_null_schema() {
    let mut request = request();
    request.additional_params = None;
    request.tools = vec![ToolDefinition {
        name: "NoArguments".into(),
        description: "No input required".into(),
        parameters: Value::Null,
    }];
    let request = native_tool_schemas(request).unwrap();
    assert!(request.tools.is_empty());
    assert_eq!(
        request.additional_params.unwrap(),
        json!({"tools": [{"functionDeclarations": [{
            "name": "NoArguments", "description": "No input required"
        }]}]})
    );
}

#[test]
fn invalid_additional_parameters_fail_before_transport() {
    for params in [json!([]), json!({"tools": {}})] {
        let mut request = request();
        request.additional_params = Some(params);
        assert!(matches!(
            native_tool_schemas(request),
            Err(CompletionError::RequestError(_))
        ));
    }
}

async fn assert_replayed_tool_names(streaming: bool) {
    use crate::types::{AssistantMessagePart as Part, ChatMessage, ChatMessageContent, Role};
    let transport = CaptureTransport::default();
    let client = gemini::Client::builder()
        .api_key("test-google-key")
        .http_client(transport.clone())
        .build()
        .unwrap();
    let model = GeminiModel::new(
        Model::try_from("google/gemini-3.8-flash").unwrap(),
        Arc::new(client),
    );
    // Exercise the same persisted-parts conversion as structured completion.
    // Two parallel calls to the same tool must retain distinct correlation ids.
    let parts = vec![
        Part::ToolCall {
            name: "QueryDatabase".into(),
            id: "call-a".into(),
            json: json!({"sql":"SELECT * FROM Books"}),
        },
        Part::ToolCall {
            name: "QueryDatabase".into(),
            id: "call-b".into(),
            json: json!({"sql":"SELECT COUNT(*) FROM Books"}),
        },
        Part::ToolCallResponseJson {
            name: "QueryDatabase".into(),
            id: "call-a".into(),
            json: json!({"rows": []}),
        },
        Part::ToolCallErr {
            name: "QueryDatabase".into(),
            id: "call-b".into(),
            description: "Read unavailable".into(),
        },
        Part::Text {
            text: "The second read failed.".into(),
        },
    ];
    let mut messages = vec![Message::user("Find books")];
    messages.extend(crate::to_rig_messages(&[ChatMessage {
        role: Role::Assistant,
        content: ChatMessageContent::AssistantMessageParts(parts),
        attachments: None,
    }]));
    messages.push(Message::user("Format the answer as JSON"));
    let mut request = request();
    request.chat_history = rig_core::OneOrMany::many(messages).unwrap();
    request.tools.clear();
    request.additional_params = None;
    request.tool_choice = None;
    request.output_schema = None;
    if streaming {
        let mut stream = model.completion().stream(request).await.unwrap();
        let _ = stream.next().await;
    } else {
        assert!(model.completion().completion(request).await.is_err());
    }
    let captured = transport.0.lock().unwrap();
    let body = &captured[0].1;
    for (index, id) in ["call-a", "call-b"].iter().enumerate() {
        let call = &body["contents"][1]["parts"][index]["functionCall"];
        let result = &body["contents"][2]["parts"][index]["functionResponse"];
        assert_eq!(call["name"], "QueryDatabase");
        assert_eq!(result["name"], call["name"]);
        assert_eq!(call["id"], *id);
        assert_eq!(result["id"], *id);
    }
    assert!(
        body["contents"][2]["parts"][0]["functionResponse"]["response"]
            .to_string()
            .contains("rows")
    );
    assert!(
        body["contents"][2]["parts"][1]["functionResponse"]["response"]
            .to_string()
            .contains("Read unavailable")
    );
}

#[tokio::test]
async fn structured_completion_replays_tool_names_with_no_tools() {
    assert_replayed_tool_names(false).await;
}

#[tokio::test]
async fn streaming_replays_tool_names_with_no_tools() {
    assert_replayed_tool_names(true).await;
}

/// History from a turn without replay state goes to Gemini unsigned, through
/// `to_rig_messages`. Its MCP calls and their results must name the tool as
/// the request declares it: under the bare name Gemini started writing its own
/// calls to the undeclared name, as reply text (`call:default_api:ExecuteCode{...}`).
#[tokio::test]
async fn unsigned_mcp_history_names_the_declared_tool() {
    use crate::types::{AssistantMessagePart as Part, ChatMessage, ChatMessageContent, Role};
    const DECLARED: &str = "mcp__macro_internal__ExecuteCode";
    let transport = CaptureTransport::default();
    let client = gemini::Client::builder()
        .api_key("test-google-key")
        .http_client(transport.clone())
        .build()
        .unwrap();
    let model = GeminiModel::new(
        Model::try_from("google/gemini-4-hydrogen").unwrap(),
        Arc::new(client),
    );
    let parts = vec![
        Part::McpToolCall {
            name: "ExecuteCode".into(),
            service: "macro_internal".into(),
            display_name: Some("Execute code".into()),
            id: "call-a".into(),
            json: json!({"acting_as": "requester", "source": "export async function main() {}"}),
        },
        Part::ToolCallResponseJson {
            name: DECLARED.into(),
            id: "call-a".into(),
            json: json!({"status": "succeeded"}),
        },
        Part::Text {
            text: "Done.".into(),
        },
    ];
    let mut messages = vec![Message::user("Update my tasks")];
    messages.extend(crate::to_rig_messages(&[ChatMessage {
        role: Role::Assistant,
        content: ChatMessageContent::AssistantMessageParts(parts),
        attachments: None,
    }]));
    messages.push(Message::user("Now the other projects"));
    let mut request = request();
    request.chat_history = rig_core::OneOrMany::many(messages).unwrap();
    request.tools = vec![ToolDefinition {
        name: DECLARED.into(),
        description: "Run a program against the Macro SDK.".into(),
        parameters: json!({"type": "object", "properties": {"source": {"type": "string"}}}),
    }];
    request.additional_params = None;
    request.tool_choice = None;
    request.output_schema = None;
    let mut stream = model.completion().stream(request).await.unwrap();
    let _ = stream.next().await;

    let captured = transport.0.lock().unwrap();
    let body = &captured[0].1;
    let declared: Vec<&Value> = body["tools"][0]["functionDeclarations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|declaration| &declaration["name"])
        .collect();
    assert_eq!(declared, vec![&json!(DECLARED)]);
    assert_eq!(
        body["contents"][1]["parts"][0]["functionCall"]["name"],
        DECLARED
    );
    assert_eq!(
        body["contents"][2]["parts"][0]["functionResponse"]["name"],
        DECLARED
    );
}

#[tokio::test]
async fn gemini_4_blocks_the_sdk_request_dump_when_trace_is_enabled() {
    use tracing::instrument::WithSubscriber;
    use tracing_subscriber::layer::SubscriberExt;

    let transport = CaptureTransport::default();
    let client = gemini::Client::builder()
        .api_key("fixture-key")
        .http_client(transport.clone())
        .build()
        .unwrap();
    let model = GeminiModel::new(Model::try_from(GEMINI_4_NEON).unwrap(), Arc::new(client));
    let subscriber =
        tracing_subscriber::registry().with(tracing_subscriber::filter::LevelFilter::TRACE);
    let result = async {
        model
            .completion()
            .completion_request("private fixture")
            .stream()
            .await
    }
    .with_subscriber(subscriber)
    .await;
    assert!(matches!(result, Err(error) if error.to_string().contains("provider request tracing")));
    assert!(transport.0.lock().unwrap().is_empty());
}

/// Answers every request with a successful response carrying `body`.
#[derive(Clone, Debug, Default)]
struct ReplyTransport(&'static [u8]);

impl HttpClientExt for ReplyTransport {
    fn send<T, U>(
        &self,
        _: Request<T>,
    ) -> impl Future<Output = http_client::Result<Response<LazyBody<U>>>> + Send + 'static
    where
        T: Into<Bytes> + Send,
        U: From<Bytes> + Send + 'static,
    {
        let bytes = Bytes::from_static(self.0);
        let body: LazyBody<U> = Box::pin(async move { Ok(U::from(bytes)) });
        std::future::ready(Ok(Response::builder().body(body).unwrap()))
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

    async fn send_streaming<T>(&self, _: Request<T>) -> http_client::Result<StreamingResponse>
    where
        T: Into<Bytes> + Send,
    {
        let event = [b"data: ".as_slice(), self.0, b"\n\n"].concat();
        let stream = futures::stream::iter([Ok(Bytes::from(event))]);
        Ok(Response::builder()
            .header("content-type", "text/event-stream")
            .body(Box::pin(stream) as http_client::sse::BoxedStream)
            .unwrap())
    }
}

/// Everything the process logs, as text.
#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What `run` logs at INFO and above, with or without the entrypoint's `WithholdModelOutput`.
async fn logs_of<T>(withhold: bool, run: impl Future<Output = T>) -> (T, String) {
    use tracing::instrument::WithSubscriber;
    use tracing_subscriber::{Layer, filter::LevelFilter, layer::SubscriberExt};

    let logs = LogBuffer::default();
    let writer = logs.clone();
    let stack = tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .with_filter(LevelFilter::INFO),
    );
    let dispatch = if withhold {
        tracing::Dispatch::new(macro_entrypoint::WithholdModelOutput::new(stack))
    } else {
        tracing::Dispatch::new(stack)
    };
    let output = run.with_subscriber(dispatch).await;
    let logs = String::from_utf8(logs.0.lock().unwrap().clone()).unwrap();
    (output, logs)
}

/// Drains a stream and says whether any item failed.
async fn stream_failed<R>(
    stream: Result<
        rig_core::streaming::StreamingCompletionResponse<R>,
        rig_core::completion::CompletionError,
    >,
) -> bool
where
    R: Clone + Unpin + rig_core::completion::GetTokenUsage,
{
    let Ok(mut stream) = stream else { return true };
    let mut failed = false;
    while let Some(item) = stream.next().await {
        failed |= item.is_err();
    }
    failed
}

/// rig logs a 200 it can't parse with the body or raw stream chunk, which is the
/// model's answer. The entrypoint swaps those events for a content-free warning.
#[tokio::test]
async fn an_unparseable_model_answer_never_reaches_the_logs() {
    // serde's message for these bodies quotes "private model answer" too.
    const GEMINI_ANSWER: &[u8] = br#"{"candidates":"private model answer"}"#;
    const COMPATIBLE_ANSWER: &[u8] = br#"{"choices":"private model answer"}"#;
    let gemini_client = gemini::Client::builder()
        .api_key("fixture-key")
        .http_client(ReplyTransport(GEMINI_ANSWER))
        .build()
        .unwrap();
    let gemini = GeminiModel::new(
        Model::try_from("google/gemini-4-hydrogen").unwrap(),
        Arc::new(gemini_client),
    );
    let compatible_client = rig_core::providers::openai::CompletionsClient::builder()
        .api_key("fixture-key")
        .http_client(ReplyTransport(COMPATIBLE_ANSWER))
        .build()
        .unwrap();
    let compatible = crate::model::openai::OpenAiChatCompletionsModel::new(
        Model::try_from("cerebras/gpt-oss-120b").unwrap(),
        Arc::new(compatible_client),
    );
    for filtered in [false, true] {
        let cases = [
            (
                "gemini",
                logs_of(filtered, async {
                    gemini
                        .completion()
                        .completion_request("prompt")
                        .send()
                        .await
                        .is_err()
                })
                .await,
            ),
            (
                "gemini streaming",
                logs_of(filtered, async {
                    stream_failed(
                        gemini
                            .completion()
                            .completion_request("prompt")
                            .stream()
                            .await,
                    )
                    .await
                })
                .await,
            ),
            (
                "openai-compatible streaming",
                logs_of(filtered, async {
                    // rig skips a chunk it can't parse, so this stream doesn't fail.
                    stream_failed(
                        compatible
                            .completion()
                            .completion_request("prompt")
                            .stream()
                            .await,
                    )
                    .await;
                    true
                })
                .await,
            ),
        ];
        for ((case, (failed, logs)), (provider, source, answer)) in cases.into_iter().zip([
            ("gemini", "response", GEMINI_ANSWER),
            ("gemini", "stream_chunk", GEMINI_ANSWER),
            ("openai", "stream_chunk", COMPATIBLE_ANSWER),
        ]) {
            assert!(failed, "{case}: the answer must not parse");
            // Without the wrapper rig really does log the answer, so the wrapper is what keeps it out.
            assert_eq!(
                logs.contains("private"),
                !filtered,
                "{case} (filtered: {filtered}): {logs}"
            );
            if filtered {
                let withheld = logs
                    .lines()
                    .find(|line| line.contains("content is withheld"))
                    .unwrap_or_else(|| panic!("{case}: no replacement warning: {logs}"));
                assert!(
                    withheld.contains(&format!("provider=\"{provider}\"")),
                    "{case}: {withheld}"
                );
                assert!(
                    withheld.contains("error_kind=\"data\""),
                    "{case}: {withheld}"
                );
                assert!(
                    withheld.contains(&format!("source=\"{source}\"")),
                    "{case}: {withheld}"
                );
                assert!(
                    withheld.contains(&format!("bytes={}", answer.len())),
                    "{case}: {withheld}"
                );
            }
        }
    }
}
