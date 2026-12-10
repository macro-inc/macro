use super::*;
use agent_code_mode_core::permissions::fake::{FakeCatalog, FakePolicies};
use agent_code_mode_core::permissions::{AgentPolicies, Kind, MethodCatalog, PermissionState};
use agent_session_core::model::AgentSessionId;
use agent_session_core::testing::test_agent_session;
use ai_toolset::ToolSet;
use macro_user_id::user_id::MacroUserIdStr;
use serde_json::{Value, json};
use std::sync::Arc;

fn context() -> (PermissionToolContext, Arc<FakePolicies>) {
    let catalog: Arc<dyn MethodCatalog> = Arc::new(FakeCatalog::sample());
    let policies = Arc::new(FakePolicies::new(catalog.clone()));
    let context = PermissionToolContext {
        permissions: PermissionSettings::new(policies.clone(), catalog),
        session: test_agent_session(AgentSessionId::new_from_uuid(macro_uuid::generate_uuid_v7())),
    };
    (context, policies)
}

async fn call(
    context: PermissionToolContext,
    tool: &str,
    arguments: Value,
) -> Result<Value, ToolCallError> {
    let request = RequestContext::new(
        MacroUserIdStr::parse_from_str("macro|owner@example.com").expect("user id"),
    );
    permission_toolset()
        .try_tool_call(context, request, tool, &arguments)
        .await
        .expect("dispatch")
}

#[test]
fn the_toolset_is_show_and_change_with_plain_descriptions() {
    let tools = permission_toolset();
    let names: Vec<_> = tools.tools.keys().map(String::as_str).collect();
    assert_eq!(names, ["ChangePermissions", "ShowPermissions"]);
    let show = &tools.tools["ShowPermissions"].description;
    let change = &tools.tools["ChangePermissions"].description;
    for description in [show, change] {
        assert!(description.contains("blocked or declined"), "{description}");
        assert!(
            description.contains("Never try blocked or declined work another way."),
            "{description}"
        );
    }
    assert!(change.contains("press Apply"), "{change}");
    assert!(show.contains("Read only"), "{show}");

    let schema =
        serde_json::to_value(&tools.tools["ChangePermissions"].input_schema).expect("schema");
    let mut required: Vec<_> = schema["required"]
        .as_array()
        .expect("required")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    required.sort_unstable();
    assert_eq!(required, ["reason", "set"]);
    let schema =
        serde_json::to_value(&tools.tools["ShowPermissions"].input_schema).expect("schema");
    assert!(
        schema
            .get("required")
            .is_none_or(|required| required.as_array().is_some_and(Vec::is_empty))
    );
}

#[tokio::test]
async fn show_returns_the_card_in_camel_case() {
    let (context, policies) = context();
    let owner = session_owner_user(&context.session.owner_id).expect("owner");
    policies.set(
        &owner,
        context.session.bot_id,
        Target::Kind { kind: Kind::Send },
        PermissionState::Ask,
    );
    let session = context.session.clone();

    let shown = call(
        context,
        "ShowPermissions",
        json!({"targets": [{"kind": "send"}, {"entity": "tasks", "kind": "write"}], "reason": "You asked."}),
    )
    .await
    .expect("show");

    assert_eq!(shown["agentId"], json!(session.bot_id.to_string()));
    assert_eq!(shown["sessionId"], json!(session.id.to_string()));
    assert!(shown["policyId"].is_string());
    assert_eq!(shown["reason"], "You asked.");
    assert_eq!(
        shown["rows"][0],
        json!({"target": {"kind": "send"}, "state": "ask", "level": "kind"})
    );
    assert_eq!(shown["rows"][1]["level"], "default");
    assert_eq!(
        shown["rows"][1]["methods"][0],
        json!({
            "method": "tasks.create",
            "entity": "tasks",
            "entityLabel": "Tasks",
            "kind": "write",
            "summary": "tasks.create summary",
        })
    );
    assert!(shown["message"].is_string());
}

#[tokio::test]
async fn change_tightens_for_the_session_owner_and_proposes_the_rest() {
    let (context, policies) = context();
    let owner = session_owner_user(&context.session.owner_id).expect("owner");
    let agent = context.session.bot_id;
    policies.set(
        &owner,
        agent,
        Target::Kind { kind: Kind::Send },
        PermissionState::Deny,
    );

    let changed = call(
        context,
        "ChangePermissions",
        json!({
            "set": [
                {"target": {"kind": "delete"}, "state": "deny"},
                {"target": {"method": "email.send"}, "state": "ask"},
            ],
            "reason": "You asked me to never delete and to ask before sending email.",
        }),
    )
    .await
    .expect("change");

    assert_eq!(
        changed["applied"],
        json!([{"target": {"kind": "delete"}, "from": "allow", "to": "deny"}])
    );
    assert_eq!(
        changed["proposed"],
        json!([{"target": {"method": "email.send"}, "current": "deny", "proposed": "ask", "methodCount": 1}])
    );
    let view = policies.view(&owner, agent).await.expect("view");
    assert_eq!(view.entries.len(), 2);
}

#[tokio::test]
async fn errors_reach_the_agent_as_fix_it_text() {
    let (context, _) = context();
    let error = call(
        context.clone(),
        "ChangePermissions",
        json!({"set": [{"target": {"method": "Task.renam"}, "state": "deny"}], "reason": "Asked."}),
    )
    .await
    .expect_err("unknown method");
    assert!(
        error
            .description
            .starts_with("The SDK has no method `Task.renam`."),
        "{}",
        error.description
    );

    let malformed = permission_toolset()
        .try_tool_call(
            context.clone(),
            RequestContext::new(
                MacroUserIdStr::parse_from_str("macro|owner@example.com").expect("user id"),
            ),
            "ChangePermissions",
            &json!({"set": [{"target": {"entity": "tasks"}, "state": "deny"}], "reason": "Asked."}),
        )
        .await
        .expect_err("malformed target")
        .to_string();
    assert!(
        malformed.contains("a target is { kind }, { entity, kind } or { method }"),
        "{malformed}"
    );

    let mut team_session = context;
    team_session.session.owner_id = model_owner::Owner::Team(uuid::Uuid::nil());
    let error = call(team_session, "ShowPermissions", json!({}))
        .await
        .expect_err("no user owner");
    assert_eq!(
        error.description,
        "This session has no owner whose permissions apply; nothing was read or changed."
    );
}
