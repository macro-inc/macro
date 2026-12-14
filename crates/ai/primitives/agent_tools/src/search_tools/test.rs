use super::*;
use ai_toolset::ToolLoader;
use schemars::Schema;
use std::sync::{Arc, Mutex};

fn tool(name: &str, description: &str) -> SearchableTool {
    SearchableTool {
        name: name.to_string(),
        description: description.to_string(),
        schema: Schema::default(),
    }
}

fn catalog() -> Vec<SearchableTool> {
    vec![
        tool(
            "mcp__slack__send_message",
            "Post a message to a Slack channel",
        ),
        tool("mcp__gmail__list_threads", "List email threads in Gmail"),
        tool("mcp__linear__create_issue", "Create a Linear issue"),
    ]
}

/// A loader that records the names of tools it was asked to load.
fn recording_loader() -> (ToolLoader, Arc<Mutex<Vec<String>>>) {
    let recorded = Arc::new(Mutex::new(Vec::new()));
    let sink = recorded.clone();
    let loader = ToolLoader::new(move |tools| {
        sink.lock()
            .unwrap()
            .extend(tools.into_iter().map(|t| t.name));
    });
    (loader, recorded)
}

fn names<'a>(tools: &[&'a SearchableTool]) -> Vec<&'a str> {
    tools.iter().map(|t| t.name.as_str()).collect()
}

fn match_names(matches: &[ToolMatch]) -> Vec<&str> {
    matches.iter().map(|m| m.name.as_str()).collect()
}

// --- search (pure ranking, loads nothing) ---

#[test]
fn search_matches_by_name() {
    let catalog = catalog();
    let results = search(&catalog, "linear");
    assert_eq!(names(&results), vec!["mcp__linear__create_issue"]);
}

#[test]
fn search_matches_by_description_case_insensitive() {
    // "EMAIL" matches the Gmail tool's description ("email threads").
    let catalog = catalog();
    let results = search(&catalog, "EMAIL");
    assert_eq!(names(&results), vec!["mcp__gmail__list_threads"]);
}

#[test]
fn search_no_match_returns_empty() {
    assert!(search(&catalog(), "notion").is_empty());
}

#[test]
fn search_empty_query_returns_all() {
    assert_eq!(search(&catalog(), "").len(), 3);
}

#[test]
fn search_multi_word_matches_any_term_and_ranks_by_term_count() {
    // "slack" + "message" both hit the Slack tool (score 2); "linear" hits the
    // Linear tool (score 1); Gmail matches none.
    let catalog = catalog();
    let results = search(&catalog, "slack message linear");
    assert_eq!(
        names(&results),
        vec!["mcp__slack__send_message", "mcp__linear__create_issue"]
    );
}

#[test]
fn search_is_uncapped() {
    let big: Vec<SearchableTool> = (0..50)
        .map(|i| tool(&format!("mcp__svc__tool_{i:02}"), "a tool"))
        .collect();
    assert_eq!(search(&big, "tool").len(), 50);
}

// --- search_and_stage (auto-loads the top matches) ---

#[test]
fn search_and_stage_loads_matched_tools() {
    let (loader, loaded) = recording_loader();

    let response = search_and_stage(&catalog(), &[], "linear gmail", Some(&loader));

    assert_eq!(
        match_names(&response.results),
        vec!["mcp__gmail__list_threads", "mcp__linear__create_issue"]
    );
    assert!(response.additional_matches.is_empty());
    assert_eq!(
        &*loaded.lock().unwrap(),
        &[
            "mcp__gmail__list_threads".to_string(),
            "mcp__linear__create_issue".to_string()
        ]
    );
}

#[test]
fn search_and_stage_caps_auto_loading_and_reports_the_rest() {
    let big: Vec<SearchableTool> = (0..MAX_AUTO_LOADED_MATCHES + 3)
        .map(|i| tool(&format!("mcp__svc__tool_{i:02}"), "a tool"))
        .collect();
    let (loader, loaded) = recording_loader();

    let response = search_and_stage(&big, &[], "tool", Some(&loader));

    // Only the top matches (in rank order) are auto-loaded...
    assert_eq!(response.results.len(), MAX_AUTO_LOADED_MATCHES);
    let loaded_names = loaded.lock().unwrap();
    assert_eq!(
        loaded_names.iter().map(String::as_str).collect::<Vec<_>>(),
        match_names(&response.results)
    );
    // ...and the remainder is reported for explicit loading, nothing dropped.
    assert_eq!(response.additional_matches.len(), 3);
    assert_eq!(
        match_names(&response.additional_matches),
        vec![
            "mcp__svc__tool_08",
            "mcp__svc__tool_09",
            "mcp__svc__tool_10"
        ]
    );
}

#[test]
fn search_and_stage_without_loader_still_returns_matches() {
    let response = search_and_stage(&catalog(), &[], "linear", None);
    assert_eq!(
        match_names(&response.results),
        vec!["mcp__linear__create_issue"]
    );
}

#[test]
fn search_and_stage_response_always_includes_both_fields() {
    // The generated frontend schema marks both fields required, so the wire
    // format must include `additional_matches` even when empty.
    let response = search_and_stage(&catalog(), &[], "linear", None);
    let json = serde_json::to_value(&response).unwrap();
    assert!(json.get("results").is_some());
    assert_eq!(json["additional_matches"], serde_json::json!([]));
}

#[test]
fn search_names_a_matching_tool_that_is_already_advertised() {
    // ExecuteCode is sent with every request, so it is never in the catalog; a
    // search for it once returned nothing and the model concluded it was gone.
    let advertised = [ToolMatch {
        name: "ExecuteCode".to_string(),
        description: "Run JavaScript against the Macro SDK".to_string(),
        parameters: None,
    }];
    let (loader, loaded) = recording_loader();
    let response = search_and_stage(&catalog(), &advertised, "ExecuteCode", Some(&loader));

    assert!(response.results.is_empty());
    assert_eq!(response.already_available, vec!["ExecuteCode".to_string()]);
    assert!(loaded.lock().unwrap().is_empty());
    let json = serde_json::to_value(&response).unwrap();
    assert_eq!(
        json["already_available"],
        serde_json::json!(["ExecuteCode"])
    );
}

#[test]
fn search_omits_already_available_when_nothing_advertised_matches() {
    let advertised = [ToolMatch {
        name: "ExecuteCode".to_string(),
        description: "Run JavaScript against the Macro SDK".to_string(),
        parameters: None,
    }];
    let response = search_and_stage(&catalog(), &advertised, "linear", None);
    let json = serde_json::to_value(&response).unwrap();
    assert!(json.get("already_available").is_none());
}

#[test]
fn blank_search_names_no_already_available_tools() {
    let advertised = [ToolMatch {
        name: "ExecuteCode".to_string(),
        description: "Run JavaScript against the Macro SDK".to_string(),
        parameters: None,
    }];
    let response = search_and_stage(&catalog(), &advertised, "  ", None);
    assert!(response.already_available.is_empty());
}

// --- load (registers named tools via the loader) ---

#[test]
fn load_loads_named_tools_and_reports_them() {
    let (loader, loaded) = recording_loader();
    let result = load(
        &catalog(),
        &["mcp__linear__create_issue".to_string()],
        Some(&loader),
    );

    assert_eq!(
        match_names(&result.loaded),
        vec!["mcp__linear__create_issue"]
    );
    assert!(result.not_found.is_empty());
    // The found tool was handed to the loader for registration.
    assert_eq!(&*loaded.lock().unwrap(), &["mcp__linear__create_issue"]);
}

#[test]
fn load_reports_unknown_names_and_loads_the_rest() {
    let (loader, loaded) = recording_loader();
    let result = load(
        &catalog(),
        &[
            "mcp__slack__send_message".to_string(),
            "mcp__nope__missing".to_string(),
        ],
        Some(&loader),
    );

    assert_eq!(
        match_names(&result.loaded),
        vec!["mcp__slack__send_message"]
    );
    assert_eq!(result.not_found, vec!["mcp__nope__missing".to_string()]);
    assert_eq!(&*loaded.lock().unwrap(), &["mcp__slack__send_message"]);
}

#[test]
fn load_without_loader_still_reports() {
    let result = load(&catalog(), &["mcp__gmail__list_threads".to_string()], None);
    assert_eq!(
        match_names(&result.loaded),
        vec!["mcp__gmail__list_threads"]
    );
    assert!(result.not_found.is_empty());
}

// --- names the agent loop reads loads back by ---

#[test]
fn tools_are_named_as_the_agent_loop_reads_them() {
    let tools = ai_toolset::AsyncToolCollection::<ToolServiceContext>::new()
        .add_tool::<SearchTools, ToolServiceContext>()
        .add_tool::<LoadTools, ToolServiceContext>();

    assert!(
        tools
            .tools
            .contains_key(ai_toolset::tool_search::SEARCH_TOOLS)
    );
    assert!(
        tools
            .tools
            .contains_key(ai_toolset::tool_search::LOAD_TOOLS)
    );
}

// --- the loaded tools' parameters ride in the result ---

#[test]
fn loaded_matches_carry_their_parameters_and_the_rest_do_not() {
    let big: Vec<SearchableTool> = (0..MAX_AUTO_LOADED_MATCHES + 1)
        .map(|i| tool(&format!("mcp__svc__tool_{i:02}"), "a tool"))
        .collect();
    let searched = search_and_stage(&big, &[], "tool", None);
    let loaded = load(&catalog(), &["mcp__gmail__list_threads".to_string()], None);

    assert!(
        searched
            .results
            .iter()
            .chain(&loaded.loaded)
            .all(|tool| tool.parameters == Some(Schema::default().to_value())),
        "{searched:?} {loaded:?}"
    );
    assert!(
        searched
            .additional_matches
            .iter()
            .all(|tool| tool.parameters.is_none())
    );
}
