use super::*;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|fixture@example.com").unwrap()
}

async fn describe(
    tool: DescribeCodeTools,
    host: CodeHost,
) -> Result<CodeToolsDescription, CodeModeError> {
    tool.describe(host, &user(), None, &CancellationToken::new())
        .await
}

#[tokio::test]
async fn entity_catalog_is_compact_and_named_entities_list_their_symbols() {
    let catalog = describe(
        DescribeCodeTools {
            task: None,
            names: vec![],
            topics: vec![],
        },
        CodeHost::Session,
    )
    .await
    .unwrap();
    assert!(catalog.tools.len() > 15);
    assert!(catalog.tools.iter().all(|doc| doc.index.is_none()));
    let docs = describe(
        DescribeCodeTools {
            task: None,
            names: vec!["documents".into(), "email".into()],
            topics: vec![],
        },
        CodeHost::Session,
    )
    .await
    .unwrap();
    let documents = docs.tools[0].index.as_deref().unwrap();
    assert!(
        documents
            .contains("`DocumentNamespace.search`: search(query, opts?): AsyncGenerator<Document>")
    );
    assert!(
        docs.tools[1]
            .index
            .as_deref()
            .unwrap()
            .contains("(`macro.email`)")
    );
    assert!(
        docs.tools
            .iter()
            .all(|doc| doc.index.as_ref().unwrap().len() < 16 * 1024)
    );
    assert!(
        describe(
            DescribeCodeTools {
                task: None,
                names: vec!["NameSearch".into()],
                topics: vec![]
            },
            CodeHost::Session
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn guide_only_discovery_omits_catalog_and_limits_are_enforced() {
    let response = describe(
        DescribeCodeTools {
            task: None,
            names: vec![],
            topics: vec![CodeGuideTopic::Examples],
        },
        CodeHost::Session,
    )
    .await
    .unwrap();
    assert!(response.tools.is_empty());
    assert_eq!(
        response.guides[0].markdown,
        include_str!("../../../SKILL.md")
    );
    assert!(
        describe(
            DescribeCodeTools {
                task: None,
                names: vec!["documents".into(); 6],
                topics: vec![]
            },
            CodeHost::Session
        )
        .await
        .is_err()
    );
    assert!(
        describe(
            DescribeCodeTools {
                task: None,
                names: vec![],
                topics: vec![CodeGuideTopic::Search; 5]
            },
            CodeHost::Session
        )
        .await
        .is_err()
    );
}

#[tokio::test]
async fn task_without_jev_reports_status_and_keeps_the_catalog() {
    let response = describe(
        DescribeCodeTools {
            task: Some("summarize my recent documents".into()),
            names: vec![],
            topics: vec![],
        },
        CodeHost::User,
    )
    .await
    .unwrap();
    let task = response.task_documentation.unwrap();
    assert_eq!(
        task.status,
        agent_code_mode_core::SelectionStatus::Unconfigured
    );
    assert!(task.entities.is_empty());
    assert!(response.tools.len() > 15);
    assert!(
        response
            .sdk_guide
            .unwrap()
            .contains("main({macro}: CodeContext)")
    );
}

#[tokio::test]
async fn user_host_rejects_session_only_guides() {
    for topic in [CodeGuideTopic::Templates, CodeGuideTopic::Examples] {
        assert!(
            describe(
                DescribeCodeTools {
                    task: None,
                    names: vec![],
                    topics: vec![topic],
                },
                CodeHost::User,
            )
            .await
            .is_err()
        );
    }
    assert!(
        describe(
            DescribeCodeTools {
                task: None,
                names: vec![],
                topics: vec![CodeGuideTopic::Search, CodeGuideTopic::Ai],
            },
            CodeHost::User,
        )
        .await
        .is_ok()
    );
}

#[test]
fn user_toolset_exposes_execute_and_discovery_without_session_fields() {
    let tools = user_toolset();
    let mut names: Vec<_> = tools.tools.keys().map(String::as_str).collect();
    names.sort();
    assert_eq!(names, ["DescribeCodeTools", "ExecuteCode", "ReadCodeDocs"]);
    let schema = serde_json::to_value(&tools.tools["ExecuteCode"].input_schema).unwrap();
    assert!(schema["properties"].get("execution_id").is_none());
    assert!(schema["properties"].get("source").is_some());
    assert!(schema["properties"].get("revise").is_some());
    let required = schema["required"].as_array();
    assert!(!required.is_some_and(|required| required.iter().any(|name| name == "source")));
}

/// The public MCP's ExecuteCode names its module the session tool's way.
#[test]
fn user_execute_code_takes_a_source_or_a_revision() {
    let call = |arguments: serde_json::Value| -> UserExecuteCode {
        serde_json::from_value(arguments).unwrap()
    };
    let source =
        serde_json::json!({"source": "export async function main() { return {data: 1}; }"});
    let revise = serde_json::json!({"revise": {
        "execution_id": "00000000-0000-0000-0000-000000000002",
        "edits": [{"old_text": "1", "new_text": "2"}],
    }});

    let named = |call: UserExecuteCode| program(&call.source, &call.revise);
    assert!(matches!(
        named(call(source.clone())),
        Ok(Program::Source(_))
    ));
    assert!(matches!(
        named(call(revise.clone())),
        Ok(Program::Revision(revision)) if revision.edits.len() == 1
    ));
    let mut both = source;
    both.as_object_mut()
        .unwrap()
        .extend(revise.as_object().unwrap().clone());
    assert!(named(call(both)).is_err());
    assert!(named(call(serde_json::json!({}))).is_err());
}

#[test]
fn session_execute_code_assigns_an_id_when_the_agent_omits_one() {
    let schema = serde_json::to_value(&toolset().tools["ExecuteCode"].input_schema).unwrap();
    assert!(schema["properties"].get("execution_id").is_some());
    let required = schema["required"].as_array().unwrap();
    assert!(!required.iter().any(|name| name == "execution_id"));
    let call: ExecuteCode = serde_json::from_value(serde_json::json!({
        "acting_as": "requester",
        "turn_id": "00000000-0000-0000-0000-000000000001",
        "source": "export async function main() { return {data: 1}; }",
    }))
    .unwrap();
    assert!(call.execution_id.is_none());
}

/// A call names its module one way: a whole `source`, or `revise` with
/// edits to an earlier execution's. Both or neither run nothing.
#[test]
fn session_execute_code_takes_a_source_or_a_revision() {
    let schema = serde_json::to_value(&toolset().tools["ExecuteCode"].input_schema).unwrap();
    let required = schema["required"].as_array().unwrap();
    assert!(!required.iter().any(|name| name == "source"));
    let call = |extra: serde_json::Value| -> ExecuteCode {
        let mut call = serde_json::json!({
            "acting_as": "requester",
            "turn_id": "00000000-0000-0000-0000-000000000001",
        });
        call.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(call).unwrap()
    };
    let source =
        serde_json::json!({"source": "export async function main() { return {data: 1}; }"});
    let revise = serde_json::json!({"revise": {
        "execution_id": "00000000-0000-0000-0000-000000000002",
        "edits": [{"old_text": "1", "new_text": "2"}],
    }});

    assert!(matches!(
        call(source.clone()).program(),
        Ok(Program::Source(_))
    ));
    assert!(matches!(
        call(revise.clone()).program(),
        Ok(Program::Revision(revision)) if revision.edits.len() == 1
    ));
    let mut both = source;
    both.as_object_mut()
        .unwrap()
        .extend(revise.as_object().unwrap().clone());
    assert!(call(both).program().is_err());
    assert!(call(serde_json::json!({})).program().is_err());
}

#[test]
fn both_execute_code_descriptions_share_one_runtime_contract() {
    let session = toolset().tools["ExecuteCode"].description.clone();
    let user = user_toolset().tools["ExecuteCode"].description.clone();
    for shared in [
        include_str!("shared/never_guess.md"),
        include_str!("shared/program.md"),
        include_str!("shared/runtime.md"),
    ] {
        assert!(session.contains(shared.trim()));
        assert!(user.contains(shared.trim()));
    }
    assert!(session.contains("execution.reviews.create"));
    assert!(!user.contains("execution.reviews.create"));
    assert!(user.contains("DescribeCodeTools with task"));
}

#[test]
fn every_code_tool_forbids_guessing_the_sdk() {
    assert!(
        unseen_execute_code_description().contains(include_str!("shared/never_guess.md").trim())
    );
    let tools = toolset().tools;
    assert!(
        tools["DescribeCodeTools"]
            .description
            .contains("Never guess a method")
    );
    assert!(
        tools["ReadCodeDocs"]
            .description
            .contains("read a result's type before using its fields")
    );
}

#[test]
fn symbols_from_an_index_read_as_their_own_references() {
    let read = ReadCodeDocs {
        symbols: vec![
            "TaskNamespace.create".into(),
            "Task".into(),
            "TaskNamespace.missing".into(),
        ],
    }
    .read()
    .unwrap();
    let references: Vec<_> = read
        .references
        .iter()
        .map(|reference| reference.symbol.as_str())
        .collect();
    assert_eq!(references, ["TaskNamespace.create", "Task"]);
    // A method's reference carries its option fields, linked by symbol.
    assert!(read.references[0].reference.contains("`opts.name`"));
    assert!(read.references[0].reference.contains("`Task`"));
    assert!(!read.references[0].reference.contains(".md"));
    assert_eq!(read.unknown, ["TaskNamespace.missing"]);
    assert!(
        ReadCodeDocs { symbols: vec![] }.read().is_err()
            && ReadCodeDocs {
                symbols: vec!["Task".into(); 11]
            }
            .read()
            .is_err()
    );
}

/// MCP clients send `code` for ExecuteCode's source, and copy the session
/// tool's turn_id onto the public one; both used to fail as unknown fields.
#[test]
fn execute_code_accepts_code_for_source_and_ignores_turn_id_on_the_public_tool() {
    let module = "export async function main() { return {data: 1}; }";
    for arguments in [
        serde_json::json!({"source": module}),
        serde_json::json!({"code": module}),
        serde_json::json!({"code": module, "turn_id": "00000000-0000-0000-0000-000000000001"}),
    ] {
        let call: UserExecuteCode = serde_json::from_value(arguments).unwrap();
        assert_eq!(call.source.as_deref(), Some(module));
    }
    let session: ExecuteCode = serde_json::from_value(serde_json::json!({
        "acting_as": "requester",
        "turn_id": "00000000-0000-0000-0000-000000000001",
        "code": module,
    }))
    .unwrap();
    assert_eq!(session.source.as_deref(), Some(module));
    // Other unknown fields are still refused.
    assert!(
        serde_json::from_value::<UserExecuteCode>(
            serde_json::json!({"source": module, "other": 1})
        )
        .is_err()
    );
    // The advertised schemas keep their one spelling.
    let schema = serde_json::to_value(schemars::schema_for!(UserExecuteCode)).unwrap();
    let properties = schema["properties"].as_object().unwrap();
    assert!(!properties.contains_key("code") && !properties.contains_key("turn_id"));
}

/// DescribeCodeTools takes names (or entities), topics (or topic), each as a
/// list, one value, or for names a comma-separated string.
#[test]
fn describe_code_tools_accepts_common_spellings_of_names_and_topics() {
    let parse = |arguments: serde_json::Value| -> DescribeCodeTools {
        serde_json::from_value(arguments).unwrap()
    };
    for arguments in [
        serde_json::json!({"names": ["tasks", "email"]}),
        serde_json::json!({"entities": ["tasks", "email"]}),
        serde_json::json!({"names": "tasks, email"}),
        serde_json::json!({"entities": "tasks,email"}),
    ] {
        assert_eq!(parse(arguments).names, ["tasks", "email"]);
    }
    assert_eq!(
        parse(serde_json::json!({"names": "tasks"})).names,
        ["tasks"]
    );
    assert!(parse(serde_json::json!({"names": null})).names.is_empty());
    assert!(parse(serde_json::json!({})).names.is_empty());
    for arguments in [
        serde_json::json!({"topics": ["search"]}),
        serde_json::json!({"topics": "search"}),
        serde_json::json!({"topic": "search"}),
        serde_json::json!({"topic": ["search"]}),
    ] {
        assert!(matches!(
            parse(arguments).topics.as_slice(),
            [CodeGuideTopic::Search]
        ));
    }
    let unknown = serde_json::from_value::<DescribeCodeTools>(serde_json::json!({"topic": "nope"}))
        .err()
        .unwrap()
        .to_string();
    assert!(unknown.contains("unknown variant"), "{unknown}");
    assert!(
        serde_json::from_value::<DescribeCodeTools>(serde_json::json!({"results_id": "x"}))
            .is_err()
    );
    let schema = serde_json::to_value(schemars::schema_for!(DescribeCodeTools)).unwrap();
    assert_eq!(schema["properties"]["names"]["type"], "array");
    assert!(schema["properties"].get("entities").is_none());
    // The description names the field it asks for.
    let description = schema["description"].as_str().unwrap();
    assert!(description.contains("names: ["), "{description}");
    assert!(!description.contains("entities omitted"), "{description}");
}

/// ReadCodeDocs takes symbols, names or entities, as a list or one
/// comma-separated string.
#[test]
fn read_code_docs_accepts_common_spellings_of_symbols() {
    for arguments in [
        serde_json::json!({"symbols": ["TaskNamespace.create", "Task"]}),
        serde_json::json!({"names": ["TaskNamespace.create", "Task"]}),
        serde_json::json!({"entities": ["TaskNamespace.create", "Task"]}),
        serde_json::json!({"symbols": "TaskNamespace.create, Task"}),
    ] {
        let call: ReadCodeDocs = serde_json::from_value(arguments).unwrap();
        assert_eq!(call.symbols, ["TaskNamespace.create", "Task"]);
    }
    assert!(serde_json::from_value::<ReadCodeDocs>(serde_json::json!({})).is_err());
    let schema = serde_json::to_value(schemars::schema_for!(ReadCodeDocs)).unwrap();
    assert_eq!(schema["properties"]["symbols"]["type"], "array");
    assert_eq!(schema["required"], serde_json::json!(["symbols"]));
}
