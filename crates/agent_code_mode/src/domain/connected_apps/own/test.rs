use super::*;
use crate::domain::connected_apps::ConnectedAppKind;
use macro_user_id::cowlike::CowLike;
use std::sync::Mutex;

/// A person with Stripe connected, whose Stripe has one read and one write.
#[derive(Default)]
struct FakeTools {
    called: Mutex<Vec<(OwnAppCaller, String)>>,
}

#[async_trait]
impl OwnAppTools for FakeTools {
    async fn connected(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<Vec<ConnectedApp>, CodeModeError> {
        Ok(vec![ConnectedApp {
            kind: ConnectedAppKind::App,
            key: "stripe".to_owned(),
            name: "Stripe".to_owned(),
        }])
    }

    async fn tools(
        &self,
        _: &OwnAppUse,
        _: &ConnectedApp,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        Ok(vec![
            ConnectedTool {
                name: "list_customers".to_owned(),
                description: None,
                input_schema: serde_json::json!({"type": "object"}),
                read_only: true,
            },
            ConnectedTool {
                name: "create_subscription".to_owned(),
                description: None,
                input_schema: serde_json::json!({"type": "object"}),
                read_only: false,
            },
        ])
    }

    async fn call(
        &self,
        usage: &OwnAppUse,
        _: &ConnectedApp,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        self.called
            .lock()
            .unwrap()
            .push((usage.caller, call.tool.clone()));
        Ok(ConnectedToolResult {
            is_error: false,
            content: Vec::new(),
            structured_content: None,
        })
    }
}

fn usage(caller: OwnAppCaller) -> OwnAppUse {
    OwnAppUse {
        user: MacroUserIdStr::parse_from_str("macro|viewer@example.com")
            .unwrap()
            .into_owned(),
        caller,
    }
}

fn page(can_change: bool) -> OwnAppCaller {
    OwnAppCaller::Page {
        artifact: Uuid::from_u128(7),
        can_change,
    }
}

fn call(tool: &str) -> CallConnectedTool {
    CallConnectedTool {
        tool: tool.to_owned(),
        arguments: serde_json::Map::new(),
    }
}

#[test]
fn a_person_and_an_artifact_page_are_admitted_and_every_other_program_is_refused() {
    let artifact = Some(Uuid::from_u128(7));
    let admitted = |artifact, scope, person_session| {
        OwnAppCaller::admit(OwnAppCredential {
            artifact,
            scope,
            person_session,
        })
    };

    assert_eq!(admitted(None, None, true).unwrap(), OwnAppCaller::Person);
    assert_eq!(
        admitted(artifact, Some(SessionScope::ArtifactUse), false).unwrap(),
        page(true)
    );
    assert_eq!(
        admitted(artifact, Some(SessionScope::ArtifactView), false).unwrap(),
        page(false)
    );
    // An agent's, a routine's or an API token's program, and an artifact
    // credential signed with a background scope.
    assert!(matches!(
        admitted(None, None, false),
        Err(CodeModeError::Forbidden)
    ));
    assert!(matches!(
        admitted(None, Some(SessionScope::NoSend), false),
        Err(CodeModeError::Forbidden)
    ));
    assert!(matches!(
        admitted(artifact, Some(SessionScope::NoSend), false),
        Err(CodeModeError::Forbidden)
    ));
    assert!(matches!(
        admitted(artifact, None, true),
        Err(CodeModeError::Forbidden)
    ));
}

#[tokio::test]
async fn a_page_reads_at_once_and_never_writes() {
    let tools = Arc::new(FakeTools::default());
    let service = OwnAppService::new(tools.clone());

    let read = service
        .call(&usage(page(false)), "stripe", call("list_customers"))
        .await;
    let write_at_use = service
        .call(&usage(page(true)), "stripe", call("create_subscription"))
        .await;
    let write_at_view = service
        .call(&usage(page(false)), "stripe", call("create_subscription"))
        .await;

    assert!(read.is_ok());
    assert!(matches!(
        write_at_use,
        Err(CodeModeError::ConfirmationRequired)
    ));
    assert!(matches!(write_at_view, Err(CodeModeError::ReadOnly)));
    assert_eq!(
        *tools.called.lock().unwrap(),
        vec![(page(false), "list_customers".to_owned())]
    );
}

#[tokio::test]
async fn the_person_writes_what_they_confirmed() {
    let tools = Arc::new(FakeTools::default());
    let service = OwnAppService::new(tools.clone());

    service
        .call(
            &usage(OwnAppCaller::Person),
            "stripe",
            call("create_subscription"),
        )
        .await
        .unwrap();

    assert_eq!(
        *tools.called.lock().unwrap(),
        vec![(OwnAppCaller::Person, "create_subscription".to_owned())]
    );
}

#[tokio::test]
async fn an_app_the_person_has_not_connected_asks_them_to_connect_it() {
    let tools = Arc::new(FakeTools::default());
    let service = OwnAppService::new(tools.clone());

    let listed = service.tools(&usage(page(true)), "linear").await;
    let called = service
        .call(&usage(OwnAppCaller::Person), "linear", call("create_issue"))
        .await;

    assert!(matches!(listed, Err(CodeModeError::AppNotConnected)));
    assert!(matches!(called, Err(CodeModeError::AppNotConnected)));
    assert!(tools.called.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_page_cannot_call_a_tool_its_app_does_not_list() {
    let tools = Arc::new(FakeTools::default());
    let service = OwnAppService::new(tools.clone());

    let called = service
        .call(&usage(page(true)), "stripe", call("delete_everything"))
        .await;

    assert!(matches!(called, Err(CodeModeError::Invalid(_))));
    assert!(tools.called.lock().unwrap().is_empty());
}
