//! Prints Macro's model-facing interface for generative UI, as production
//! builds it at this commit, and decodes views with the real decoder.
//!
//! `dump [views|generative-ui]`: one JSON object with the agent session's and
//! legacy chat's system prompts and the tool definitions each sends to
//! providers, for a person without (`views`, the default) or with the
//! generative-UI flag.
//! `decode`: one view per stdin line, one `{"ok": view}` or `{"error":
//! problem}` per stdout line.

use ai_toolset::{RequestSchema, ToolSet};
use dynamic_ui::Offer;
use schemars::JsonSchema;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufRead, Write};

/// How agent sessions name the code-mode MCP server's tools (`rig_engine.rs`).
const CODE_MODE_SERVER: &str = "mcp__macro_internal__";

fn main() {
    match std::env::args().nth(1).as_deref() {
        Some("dump") => match std::env::args().nth(2).as_deref() {
            None | Some("views") => dump(Offer::Views),
            Some("generative-ui") => dump(Offer::GenerativeUi),
            Some(other) => {
                eprintln!("unknown offer {other}: views or generative-ui");
                std::process::exit(2);
            }
        },
        Some("decode") => decode(),
        _ => {
            eprintln!("usage: genui_eval_interface dump [views|generative-ui] | decode");
            std::process::exit(2);
        }
    }
}

/// A tool as providers receive it: the description lifted out of the schema
/// and every object schema given `properties` (`agent::tool_adapter`).
fn definition(name: String, tool: &RequestSchema) -> Value {
    let mut parameters = serde_json::to_value(&tool.schema).expect("a schema serializes");
    agent::normalize_request_schema(&mut parameters);
    let in_schema = parameters
        .as_object_mut()
        .and_then(|schema| schema.remove("description"))
        .and_then(|value| value.as_str().map(str::to_owned));
    let description = [Some(tool.description.clone()), in_schema]
        .into_iter()
        .flatten()
        .find(|text| !text.trim().is_empty())
        .unwrap_or_else(|| name.clone());
    json!({ "name": name, "description": description, "parameters": parameters })
}

/// The tools a toolset sends on every request: its schemas less the deferred
/// ones, which the model loads with `LoadTools`.
fn eager(tools: &ai_tools::ToolSetWithPrompt) -> Vec<Value> {
    let deferred: HashSet<&str> = tools
        .deferred
        .iter()
        .map(|tool| tool.name.as_str())
        .collect();
    let mut schemas = tools.toolset.request_schemas().unwrap_or_default();
    schemas.sort_by(|a, b| a.name.cmp(&b.name));
    schemas
        .iter()
        .filter(|tool| !deferred.contains(tool.name.as_str()))
        .map(|tool| definition(tool.name.clone(), tool))
        .collect()
}

/// `DisplayResults`' arguments with every widget in the schema, as its input
/// schema would be generated without `ViewWithoutGenerativeUi`.
#[derive(JsonSchema)]
#[schemars(
    title = "DisplayResults",
    description = include_str!("../../../../crates/ai_tools/src/display_results/description.md")
)]
#[expect(dead_code, reason = "only describes the arguments to the model")]
struct GenerativeDisplayResults {
    view: dynamic_ui::View,
}

/// Swaps in what a person with the generative-UI flag is offered: the
/// generative PresentView schema in ExecuteCode's description, and
/// DisplayResults with every widget. Production wires the offer per person;
/// these are the same Rust schemas it chooses between.
fn offer_generative_ui(session_tools: &mut [Value], chat_tools: &mut [Value]) {
    let classic = dynamic_ui::present_view_schema(Offer::Views);
    let generative = dynamic_ui::present_view_schema(Offer::GenerativeUi);
    let execute = session_tools
        .iter_mut()
        .find(|tool| tool["name"] == format!("{CODE_MODE_SERVER}ExecuteCode"))
        .expect("the session offers ExecuteCode");
    let description = execute["description"]
        .as_str()
        .expect("a description")
        .to_owned();
    assert!(
        description.contains(&classic),
        "ExecuteCode's description no longer embeds the classic PresentView schema"
    );
    execute["description"] = Value::String(description.replacen(&classic, &generative, 1));

    let validated =
        ai_toolset::schema::generate_validated_input_schema::<GenerativeDisplayResults>()
            .expect("the generative DisplayResults schema validates");
    let display = definition(
        validated.name.clone(),
        &RequestSchema {
            name: validated.name,
            description: validated.description,
            schema: validated.schema,
        },
    );
    let slot = chat_tools
        .iter_mut()
        .find(|tool| tool["name"] == "DisplayResults")
        .expect("chat offers DisplayResults");
    *slot = display;
}

fn dump(offer: Offer) {
    // Agent session, code mode: the preamble and the code-mode tools prompt
    // (`rig_engine::system_prompt`, a routed turn), the native tools, and
    // the code-mode MCP tools.
    let session = ai_tools::tools_for_agent_code_mode();
    let session_prompt = format!("{}{}", prompt::agent_session::PROMPT, session.routed_prompt);
    let mut session_tools = eager(&session);
    let code_mode = agent_code_mode::inbound::toolset::toolset();
    let mut code_tools = code_mode.request_schemas().unwrap_or_default();
    code_tools.sort_by(|a, b| a.name.cmp(&b.name));
    session_tools.extend(
        code_tools
            .iter()
            .map(|tool| definition(format!("{CODE_MODE_SERVER}{}", tool.name), tool)),
    );

    // Legacy chat: the chat host's prompt and eager tools, DisplayResults
    // among them.
    let chat = ai_tools::tools_for(ai_tools::AiHost::Chat);
    let mut chat_tools = eager(&chat);
    if offer == Offer::GenerativeUi {
        offer_generative_ui(&mut session_tools, &mut chat_tools);
    }
    let output = json!({
        "offer": match offer {
            Offer::Views => "views",
            Offer::GenerativeUi => "generative-ui",
        },
        "session": {
            "systemPrompt": session_prompt,
            "tools": session_tools,
            "deferredTools": session.deferred.iter().map(|tool| &tool.name).collect::<Vec<_>>(),
            "codeModeServerPrefix": CODE_MODE_SERVER,
        },
        "chat": {
            "systemPrompt": chat.prompt.to_string(),
            "tools": chat_tools,
            "deferredTools": chat.deferred.iter().map(|tool| &tool.name).collect::<Vec<_>>(),
        },
        "presentViewSchema": serde_json::from_str::<Value>(&dynamic_ui::present_view_schema(offer))
            .expect("the schema is JSON"),
    });
    println!("{output:#}");
}

fn decode() {
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line.expect("stdin is readable");
        if line.trim().is_empty() {
            continue;
        }
        let result = match serde_json::from_str::<Value>(&line) {
            Ok(view) => match dynamic_ui::decode_view(&view) {
                Ok(view) => json!({ "ok": view }),
                Err(problem) => json!({ "error": problem }),
            },
            Err(error) => json!({ "error": format!("not JSON: {error}") }),
        };
        writeln!(stdout, "{result}").expect("stdout is writable");
        stdout.flush().expect("stdout is writable");
    }
}
