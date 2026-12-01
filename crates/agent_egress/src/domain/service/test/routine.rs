use super::*;
use crate::domain::model::{McpCaller, RoutineAppGrant};
use crate::domain::ports::ActorMcpTransport;
use crate::domain::service::RoutineMcpExchange;
use serde_json::{Value, json};

/// Answers every exchange, and records each with the caller it ran for.
#[derive(Default)]
struct RunTransport(Mutex<Vec<(McpCaller, Value)>>);

#[async_trait::async_trait]
impl ActorMcpTransport for RunTransport {
    async fn exchange(
        &self,
        caller: McpCaller,
        _: MacroUserIdStr<'static>,
        _: UpstreamCall,
        request: Value,
    ) -> Result<Value, EgressError> {
        self.0.lock().unwrap().push((caller, request.clone()));
        Ok(json!({"content":[{"type":"text","text":"ok"}]}))
    }
}

fn run_grant(apps: &[&str]) -> RoutineAppGrant {
    RoutineAppGrant {
        owner: owner(),
        agent: bot_id::MACRO_NEW_BOT_ID,
        run: uuid::Uuid::from_u128(0x7e11),
        apps: apps
            .iter()
            .map(|app| connectors::ConnectorId::parse(app).unwrap())
            .collect(),
    }
}

fn call(tool: &str) -> Value {
    json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":tool,"arguments":{"limit":5}}})
}

/// A code step's call to an app its routine declares runs in the owner's
/// account, for the run, held to exactly the declared apps, with nothing
/// held for approval: the owner's own program prompts it.
#[tokio::test]
async fn a_routines_call_runs_for_its_run_within_the_declared_apps() {
    let transport = Arc::new(RunTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::knowing()).with_actor_mcp(transport.clone());
    let grant = run_grant(&["stripe"]);

    let result = service
        .routine_exchange(
            &grant,
            &McpServerSlug::parse("stripe").unwrap(),
            call("list_charges"),
        )
        .await
        .unwrap();

    assert_eq!(result, json!({"content":[{"type":"text","text":"ok"}]}));
    assert_eq!(
        service.credentials.asked.lock().unwrap()[0].0,
        owner().to_string()
    );
    assert_eq!(
        *service.credentials.selections.lock().unwrap(),
        vec![connectors::Selection::Apps(grant.apps.clone())]
    );
    let sent = transport.0.lock().unwrap();
    assert_eq!(sent[0].0, McpCaller::RoutineRun(grant.run));
    assert_eq!(sent[0].1["params"]["arguments"], json!({"limit":5}));
    assert!(service.approvals.held_in_process.lock().unwrap().is_empty());
}

/// An app the routine doesn't declare is refused as a tool result, never
/// sent.
#[tokio::test]
async fn a_routine_never_reaches_an_app_it_does_not_declare() {
    let transport = Arc::new(RunTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::out_of_scope()).with_actor_mcp(transport.clone());

    let result = service
        .routine_exchange(
            &run_grant(&["stripe"]),
            &McpServerSlug::parse("linear").unwrap(),
            call("search"),
        )
        .await
        .unwrap();

    assert_eq!(result["isError"], true);
    assert!(transport.0.lock().unwrap().is_empty());
}

/// A write its app has its owner confirm, which an Ask AI step would hold
/// for them, is refused to a code step, which has nobody to ask; its reads
/// still run.
#[tokio::test]
async fn a_routines_code_never_makes_a_write_its_owner_confirms() {
    let transport = Arc::new(RunTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::knowing()).with_actor_mcp(transport.clone());
    let grant = run_grant(&["google_drive"]);
    let drive = McpServerSlug::parse("google_drive").unwrap();

    let refused = service
        .routine_exchange(&grant, &drive, call("update_file"))
        .await
        .unwrap();
    assert_eq!(refused["isError"], true);
    let text = refused["content"][0]["text"].as_str().unwrap();
    assert!(text.contains("Ask AI step"), "{text}");
    assert!(transport.0.lock().unwrap().is_empty());

    service
        .routine_exchange(&grant, &drive, call("read_file_content"))
        .await
        .unwrap();
    assert_eq!(transport.0.lock().unwrap().len(), 1);
    assert!(service.approvals.held_in_process.lock().unwrap().is_empty());
}

/// An app the owner hasn't connected answers how to connect it, as an
/// agent's call does, and nothing is sent.
#[tokio::test]
async fn a_routines_call_to_an_unconnected_app_says_so() {
    let transport = Arc::new(RunTransport::default());
    let service =
        gated(prompted_by(None), SpyCredentials::unconnected()).with_actor_mcp(transport.clone());

    let result = service
        .routine_exchange(
            &run_grant(&["stripe"]),
            &McpServerSlug::parse("stripe").unwrap(),
            call("list_charges"),
        )
        .await
        .unwrap();

    assert_eq!(result["isError"], true);
    assert!(transport.0.lock().unwrap().is_empty());
}
