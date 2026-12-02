use super::DisplayResults;
use crate::{AiHost, tools_for};
use ai_toolset::{ToolSet, schema::generate_validated_input_schema};
use serde_json::{Value, json};

fn assert_local_refs_resolve(root: &Value, node: &Value) {
    match node {
        Value::Object(fields) => {
            if let Some(reference) = fields.get("$ref").and_then(Value::as_str) {
                let pointer = reference.strip_prefix('#').expect("local schema reference");
                assert!(
                    root.pointer(pointer).is_some(),
                    "unresolved reference {reference}"
                );
            }
            for child in fields.values() {
                assert_local_refs_resolve(root, child);
            }
        }
        Value::Array(items) => {
            for child in items {
                assert_local_refs_resolve(root, child);
            }
        }
        _ => {}
    }
}

#[test]
fn provider_schema_contains_the_recursive_view_contract_at_the_tool_root() {
    let validated = generate_validated_input_schema::<DisplayResults>().expect("valid schema");
    assert_eq!(validated.name, "DisplayResults");
    assert!(!validated.description.contains("ReadActivity"));
    let schema = serde_json::to_value(validated.schema).expect("serialize schema");
    assert_eq!(schema["required"], json!(["view"]));
    assert_eq!(schema["properties"]["view"]["required"], json!(["widgets"]));
    assert_local_refs_resolve(&schema, &schema);

    let variants = schema["properties"]["view"]["properties"]["widgets"]["items"]["anyOf"]
        .as_array()
        .expect("widget variants");
    let names = variants
        .iter()
        .map(|variant| variant["properties"]["type"]["const"].as_str().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            "md",
            "timeline",
            "list",
            "channelMessage",
            "events",
            "cards",
            "tags",
            "agentUpdates",
            "botCredential",
            "chart",
            "container"
        ]
    );
    let children = &variants[10]["properties"]["children"]["items"]["$ref"];
    assert!(
        children.is_string(),
        "a container's children refer back to the widget"
    );
}

#[test]
fn chat_advertises_the_complete_contract() {
    let toolset = tools_for(AiHost::Chat);
    let display = toolset
        .toolset
        .request_schemas()
        .expect("request schemas")
        .into_iter()
        .find(|tool| tool.name == "DisplayResults")
        .expect("DisplayResults available");
    let schema = serde_json::to_value(display.schema).expect("serialize schema");
    assert!(schema["properties"]["view"]["properties"]["widgets"].is_object());
    assert!(schema["$defs"].is_object());
    assert_local_refs_resolve(&schema, &schema);
}

#[test]
fn display_results_is_chat_only() {
    // Agent sessions present views with the harness's execution.views.present instead.
    for host in [AiHost::AgentSession, AiHost::ChannelBot, AiHost::Mcp] {
        let toolset = tools_for(host);
        assert!(
            !toolset.toolset.tools.contains_key("DisplayResults"),
            "{host:?}"
        );
    }

    let channel_tools = tools_for(AiHost::ChannelBot);
    assert!(channel_tools.toolset.tools.contains_key("SearchTools"));
    assert!(channel_tools.toolset.tools.contains_key("LoadTools"));
}

#[test]
fn a_view_that_does_not_decode_fails_the_call_without_echoing_it() {
    let error = serde_json::from_value::<DisplayResults>(json!({
        "view": { "widgets": [{ "type": "md", "markdown": "private text" }, { "type": "slides" }] }
    }))
    .expect_err("an unknown widget type");
    assert_eq!(
        error.to_string(),
        "view.widgets[1].type should be one of `md`, `timeline`, `list`, `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart`, `container`"
    );
}

fn chat_display_results(offer: dynamic_ui::Offer) -> (String, Value) {
    let display = crate::tools_for_chat(offer)
        .toolset
        .request_schemas()
        .expect("request schemas")
        .into_iter()
        .find(|tool| tool.name == "DisplayResults")
        .expect("DisplayResults available");
    let schema = serde_json::to_value(display.schema).expect("serialize schema");
    (display.description, schema)
}

/// Only a chat whose owner has generative UI tells the model about its
/// widgets; every other chat reads `DisplayResults` as before, and both
/// decode every widget.
#[test]
fn only_generative_ui_chats_offer_its_widgets() {
    let (views_description, views) = chat_display_results(dynamic_ui::Offer::Views);
    let (generative_description, generative) =
        chat_display_results(dynamic_ui::Offer::GenerativeUi);
    let today = tools_for(AiHost::Chat)
        .toolset
        .request_schemas()
        .expect("request schemas")
        .into_iter()
        .find(|tool| tool.name == "DisplayResults")
        .expect("DisplayResults available");
    assert_eq!(views_description, today.description);
    assert_eq!(views, serde_json::to_value(today.schema).unwrap());
    assert_local_refs_resolve(&generative, &generative);

    let views = views.to_string();
    let generative = generative.to_string();
    for name in [
        r#""table""#,
        r#""stats""#,
        r#""comparison""#,
        r#""choices""#,
        r#""callout""#,
        r#""steps""#,
        r#""donut""#,
        r#""stacked""#,
    ] {
        assert!(!views.contains(name), "{name}");
        assert!(generative.contains(name), "{name}");
    }
    assert!(!views_description.contains("comparison"));
    assert!(generative_description.contains("comparison"));

    let stats = json!({ "view": { "widgets": [{ "type": "stats", "items": [{ "label": "Signups", "value": 4 }] }] } });
    // A model never told about stats is refused it as before generative UI,
    // and retries with today's widgets.
    let refused = serde_json::from_value::<DisplayResults>(stats.clone())
        .expect_err("only generative UI decodes stats");
    assert!(
        refused
            .to_string()
            .starts_with("view.widgets[0].type should be one of `md`"),
        "{refused}"
    );
    assert!(!refused.to_string().contains("`stats`"), "{refused}");
    serde_json::from_value::<super::GenerativeDisplayResults>(stats).expect("stats decode");
}

/// What a model without generative UI reads, as compact text with its key
/// order, must stay what it was before generative UI. The `main/` files were
/// generated on main before it: never regenerate them; delete them with the
/// flag.
#[test]
fn flag_off_texts_are_what_they_were_before_generative_ui() {
    let display = tools_for(AiHost::Chat)
        .toolset
        .request_schemas()
        .expect("request schemas")
        .into_iter()
        .find(|tool| tool.name == "DisplayResults")
        .expect("DisplayResults available");
    assert_eq!(
        display.description,
        include_str!("main/display_results_description.txt")
    );
    assert_eq!(
        serde_json::to_string(display.schema.as_value()).unwrap(),
        include_str!("main/display_results_schema.txt").trim_end()
    );
    assert_eq!(
        dynamic_ui::present_view_schema(dynamic_ui::Offer::Views),
        include_str!("main/present_view_schema.txt").trim_end()
    );
}
