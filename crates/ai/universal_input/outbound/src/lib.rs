#![deny(missing_docs)]
//! Part of `universal_input`: the outbound adapters behind the core's ports: storage, queues and external clients.
//!
//! Tool-free extraction adapters for Clairic and the shared model router.

pub mod clairic;
pub mod temporal;
#[cfg(test)]
mod test;
pub mod thread_due_date;
use agent_loop::{Message, complete_with_history_and_params};
use {ai_usage_core::UsageContext, ai_usage_core::UsageRecorder};
use serde_json::{Value, json};
use std::sync::Arc;
use universal_input_core::{
    ExtractInputRequest, FIELD_EXTRACTION_GUIDANCE, FieldExtractor, InputError, InputIntent,
    InputSuggestions,
};

const EXTRACTION_MODEL: &str = "fireworks/nemotron-lightning-3p5-30b-a3b";

/// Tool-free Nemotron extraction through the shared model router and usage recorder.
pub struct AgentFieldExtractor {
    recorder: Arc<dyn UsageRecorder>,
}

impl AgentFieldExtractor {
    /// Create an extractor that attributes completed requests to the supplied recorder.
    pub fn new(recorder: Arc<dyn UsageRecorder>) -> Self {
        Self { recorder }
    }
}

fn extraction_schema(fields: &[&str], lists: &[&str]) -> Value {
    let properties = fields
        .iter()
        .map(|field| {
            let schema = match *field {
                name if lists.contains(&name) => {
                    json!({"type": "array", "items": {"type": "string"}})
                }
                "properties" => json!({"type": "array", "items": {
                    "type": "object", "additionalProperties": false,
                    "required": ["name", "values"],
                    "properties": {
                        "name": {"type": "string"},
                        "values": {"type": "array", "items": {"type": "string"}}
                    }
                }}),
                _ => json!({"type": ["string", "null"]}),
            };
            ((*field).to_owned(), schema)
        })
        .collect::<serde_json::Map<_, _>>();
    json!({"type": "object", "additionalProperties": false, "required": fields, "properties": properties})
}

fn decode_suggestions(intent: InputIntent, fields: Value) -> Result<InputSuggestions, InputError> {
    serde_json::from_value(json!({"intent": intent, "suggestions": fields}))
        .map_err(|_| InputError::Extraction)
}

impl AgentFieldExtractor {
    #[tracing::instrument(name = "universal_input.content", skip_all, err, fields(
        intent = ?input.intent,
        gen_ai.request.model = EXTRACTION_MODEL,
        input.prompt_version = universal_input_core::telemetry::PROMPT_VERSION, input.recipe_version = universal_input_core::telemetry::RECIPE_VERSION,
    ))]
    async fn complete(
        &self,
        input: &ExtractInputRequest,
        schema: Value,
        guidance: &str,
        mut turns: Vec<Message>,
        usage: UsageContext,
    ) -> Result<Value, InputError> {
        let system = format!(
            "{}\n{}\nJSON schema: {}",
            FIELD_EXTRACTION_GUIDANCE, guidance, schema
        );
        turns.push(draft_turn(
            &input.text,
            input.intent,
            &input.property_definitions,
        ));
        let result = complete_with_history_and_params(
            EXTRACTION_MODEL,
            &system,
            turns,
            Some(json!({"reasoning_effort": "none", "temperature": 0,
                "response_format": {"type": "json_schema", "json_schema": {
                    "name": "UniversalInputFields", "strict": true, "schema": schema
                }}
            })),
            self.recorder.as_ref(),
            usage,
        )
        .await
        .map_err(|_| InputError::Extraction)?;
        serde_json::from_str(&result).map_err(|_| InputError::Extraction)
    }
}

impl FieldExtractor for AgentFieldExtractor {
    async fn extract(
        &self,
        input: &ExtractInputRequest,
        usage: UsageContext,
    ) -> Result<InputSuggestions, InputError> {
        if input.intent == InputIntent::Search {
            return Err(InputError::Extraction);
        }
        let schema = extraction_schema(
            input.intent.extraction_fields(),
            &["recipients", "cc", "bcc", "guests"],
        );
        decode_suggestions(
            input.intent,
            self.complete(
                input,
                schema,
                input.intent.extraction_guidance(),
                vec![],
                usage,
            )
            .await?,
        )
    }
}

impl universal_input_core::search::SearchExtractor for AgentFieldExtractor {
    #[tracing::instrument(name = "universal_input.search_type", skip_all, err)]
    async fn select_search_type(
        &self,
        input: &ExtractInputRequest,
        usage: UsageContext,
    ) -> Result<universal_input_core::search::SearchType, InputError> {
        let schema = json!({"type":"object", "additionalProperties":false, "required":["search_scope"], "properties":{"search_scope":{"type":["string","null"]}}});
        let fields = self
            .complete(
                input,
                schema,
                include_str!("../../core/prompts/typed_search_scope_prompt.txt"),
                vec![],
                usage,
            )
            .await?;
        let scope: Option<String> = serde_json::from_value(
            fields
                .get("search_scope")
                .ok_or(InputError::Extraction)?
                .clone(),
        )
        .map_err(|_| InputError::Extraction)?;
        universal_input_core::search::SearchType::from_scope(scope.as_deref())
    }

    #[tracing::instrument(name = "universal_input.search_fields", skip_all, err, fields(?search_type))]
    async fn extract_search(
        &self,
        input: &ExtractInputRequest,
        search_type: universal_input_core::search::SearchType,
        usage: UsageContext,
    ) -> Result<universal_input_core::search::SearchSuggestions, InputError> {
        let schema = search_schema(input, search_type);
        let mut guidance = format!(
            "Selected search type: {:?}\n{}",
            search_type,
            include_str!("../../core/prompts/extract_search_prompt.txt")
        );
        for field in search_type.fields() {
            guidance.push_str(&format!(
                "\n{field}: {}",
                search_type.guidance(&field).ok_or(InputError::Extraction)?
            ));
        }
        let fields = self
            .complete(input, schema, &guidance, search_turns(search_type), usage)
            .await?;
        decode_search(input, search_type, fields)
    }
}

/// Worked document searches, sent to the fallback model as earlier turns. It
/// ignores examples written into its instructions and then keeps the request
/// ("all the documents", "budget docs", "last week") in the query; answered
/// turns are what it follows.
fn search_turns(search_type: universal_input_core::search::SearchType) -> Vec<Message> {
    if search_type != universal_input_core::search::SearchType::DocumentOrFile {
        return vec![];
    }
    include_str!("../../core/prompts/search_document_examples.txt")
        .lines()
        .filter_map(|line| line.split_once(" -> "))
        .flat_map(|(draft, answer)| {
            [
                draft_turn(draft, InputIntent::Search, &[]),
                Message::assistant(answer),
            ]
        })
        .collect()
}

/// The user turn carrying a draft, for real drafts and worked examples alike.
fn draft_turn(
    draft: &str,
    intent: InputIntent,
    property_definitions: &[universal_input_core::InputPropertyDefinition],
) -> Message {
    Message::user(
        json!({"draft": draft, "intent": intent, "property_definitions": property_definitions})
            .to_string(),
    )
}

fn search_schema(
    input: &ExtractInputRequest,
    search_type: universal_input_core::search::SearchType,
) -> Value {
    let mut schema = search_type.schema();
    if search_type == universal_input_core::search::SearchType::Task {
        for name in ["status", "priority"] {
            let options: Vec<_> = input
                .property_definitions
                .iter()
                .filter(|definition| definition.name.eq_ignore_ascii_case(name))
                .flat_map(|definition| definition.options.clone())
                .collect();
            if options.is_empty() {
                schema["properties"][name]["maxItems"] = json!(0);
            } else {
                schema["properties"][name]["items"]["enum"] = json!(options);
            }
        }
    }
    schema
}

fn decode_search(
    input: &ExtractInputRequest,
    search_type: universal_input_core::search::SearchType,
    mut fields: Value,
) -> Result<universal_input_core::search::SearchSuggestions, InputError> {
    if !fields.is_object() {
        return Err(InputError::Extraction);
    }
    if search_type == universal_input_core::search::SearchType::Task {
        for name in ["status", "priority"] {
            for value in fields
                .get_mut(name)
                .and_then(Value::as_array_mut)
                .ok_or(InputError::Extraction)?
            {
                let text = value.as_str().ok_or(InputError::Extraction)?;
                let options: Vec<_> = input
                    .property_definitions
                    .iter()
                    .filter(|definition| definition.name.eq_ignore_ascii_case(name))
                    .flat_map(|definition| &definition.options)
                    .filter(|option| option.eq_ignore_ascii_case(text))
                    .collect();
                if options.len() != 1 {
                    return Err(InputError::Extraction);
                }
                *value = json!(options[0]);
            }
        }
    }
    fields["type"] = serde_json::to_value(search_type).map_err(|_| InputError::Extraction)?;
    serde_json::from_value(fields).map_err(|_| InputError::Extraction)
}
