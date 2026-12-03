use super::*;
use agent_egress_core::error::EgressError;
use std::sync::Mutex;
use {connectors_outbound::fake::FakeConnection, connectors_outbound::fake::FakeConnectors};

fn teammate() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("teammate@agents.macro.invalid").unwrap()
}

/// Records each exchange's account, destination and method, and answers a
/// listing with one tool and a call with `done`.
#[derive(Default)]
struct Egress(Mutex<Vec<(String, McpDestination, String)>>);

impl AccountMcpExchange for Egress {
    async fn exchange_own(
        &self,
        user: &MacroUserIdStr<'static>,
        destination: &McpDestination,
        request: Value,
    ) -> Result<Value, EgressError> {
        let method = request["method"].as_str().unwrap_or_default().to_owned();
        self.0
            .lock()
            .unwrap()
            .push((user.to_string(), destination.clone(), method.clone()));
        if method == "tools/list" {
            Ok(json!({"tools": [{"name": "create_issue", "description": "Create an issue"}]}))
        } else {
            Ok(json!({"content": [{"type": "text", "text": "done"}], "isError": false}))
        }
    }
}

/// The teammate holds Linear, a server added by URL, and a disabled Asana.
fn apps(
    egress: Arc<Egress>,
) -> AccountConnectedApps<Egress, connectors_outbound::composition::Connectors> {
    let connections = FakeConnectors::new()
        .with_connection(&teammate(), FakeConnection::app("linear"))
        .with_connection(&teammate(), FakeConnection::app("asana").disabled())
        .with_connection(
            &teammate(),
            FakeConnection::server("https://mcp.example.com/mcp").named("Example"),
        )
        .build();
    AccountConnectedApps {
        egress,
        connections: Arc::new(connections),
    }
}

#[tokio::test]
async fn a_teammate_lists_every_usable_connection_it_holds() {
    let listed = apps(Arc::new(Egress::default()))
        .apps(&teammate())
        .await
        .unwrap();

    let mut keys: Vec<_> = listed
        .iter()
        .map(|app| (app.kind, app.key.clone()))
        .collect();
    keys.sort_by(|a, b| a.1.cmp(&b.1));
    let custom = CustomMcpServerKey::for_url("https://mcp.example.com/mcp");
    let mut expected = vec![
        (ConnectedAppKind::App, "linear".to_owned()),
        (ConnectedAppKind::Custom, custom.as_str().to_owned()),
    ];
    expected.sort_by(|a, b| a.1.cmp(&b.1));
    assert_eq!(keys, expected);
    let server = listed
        .iter()
        .find(|app| app.kind == ConnectedAppKind::Custom)
        .unwrap();
    assert_eq!(server.name, "Example");
}

#[tokio::test]
async fn a_teammate_calls_and_lists_as_itself_through_the_egress_service() {
    let egress = Arc::new(Egress::default());
    let apps = apps(egress.clone());
    let linear = ConnectedAppRef {
        kind: ConnectedAppKind::App,
        key: "linear".into(),
    };

    let tools = apps.tools(&teammate(), &linear).await.unwrap();
    let result = apps
        .call(
            &teammate(),
            &linear,
            CallConnectedTool {
                tool: "create_issue".into(),
                arguments: serde_json::Map::new(),
            },
        )
        .await
        .unwrap();

    assert_eq!(tools[0].name, "create_issue");
    assert!(!result.is_error);
    let sent = egress.0.lock().unwrap();
    let destination = McpDestination::Connected(McpServerSlug::parse("linear").unwrap());
    assert_eq!(
        *sent,
        vec![
            (
                teammate().to_string(),
                destination.clone(),
                "tools/list".to_owned()
            ),
            (teammate().to_string(), destination, "tools/call".to_owned()),
        ]
    );
}

#[tokio::test]
async fn a_key_that_names_no_app_is_not_found() {
    let egress = Arc::new(Egress::default());

    let missing = apps(egress.clone())
        .tools(
            &teammate(),
            &ConnectedAppRef {
                kind: ConnectedAppKind::Custom,
                key: "not a key".into(),
            },
        )
        .await;

    assert!(matches!(missing, Err(CodeModeError::NotFound)));
    assert!(egress.0.lock().unwrap().is_empty());
}
