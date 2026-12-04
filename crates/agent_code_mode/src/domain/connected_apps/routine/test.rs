use super::*;
use crate::domain::connected_apps::ConnectedAppKind;
use std::sync::{Arc, Mutex};

const ROUTINE: Uuid = Uuid::from_u128(0x1);
const RUN: Uuid = Uuid::from_u128(0x2);

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

fn app(key: &str) -> ConnectedApp {
    ConnectedApp {
        kind: ConnectedAppKind::App,
        key: key.to_owned(),
        name: key.to_owned(),
    }
}

/// A routine declaring Stripe and Linear, running or not.
struct Runs(Option<Uuid>);

#[async_trait]
impl RoutineRuns for Runs {
    async fn routine(&self, routine: Uuid) -> Result<Option<DeclaringRoutine>, CodeModeError> {
        Ok((routine == ROUTINE).then(|| DeclaringRoutine {
            owner: owner(),
            apps: vec![app("stripe"), app("linear")],
            run: self.0,
        }))
    }
}

/// The owner has connected Stripe only; records every call.
#[derive(Default)]
struct Apps(Mutex<Vec<(Uuid, String, String)>>);

#[async_trait]
impl RoutineAppTools for Apps {
    async fn connected(
        &self,
        _: &MacroUserIdStr<'static>,
        apps: &[ConnectedApp],
    ) -> Result<Vec<ConnectedApp>, CodeModeError> {
        Ok(apps
            .iter()
            .filter(|app| app.key == "stripe")
            .cloned()
            .collect())
    }

    async fn tools(
        &self,
        _: &RoutineAppUse,
        _: &ConnectedApp,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        Ok(vec![ConnectedTool {
            name: "list_charges".to_owned(),
            description: None,
            input_schema: serde_json::json!({"type": "object"}),
            read_only: false,
        }])
    }

    async fn call(
        &self,
        usage: &RoutineAppUse,
        app: &ConnectedApp,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        self.0
            .lock()
            .unwrap()
            .push((usage.run, app.key.clone(), call.tool));
        Ok(ConnectedToolResult {
            is_error: false,
            content: Vec::new(),
            structured_content: Some(serde_json::json!({"charges": []})),
        })
    }
}

fn service(run: Option<Uuid>) -> (RoutineAppService, Arc<Apps>) {
    let apps = Arc::new(Apps::default());
    (
        RoutineAppService::new(Arc::new(Runs(run)), apps.clone()),
        apps,
    )
}

fn caller<'a>(user: &'a MacroUserIdStr<'static>, dry_run: bool) -> RoutineCaller<'a> {
    RoutineCaller {
        user,
        signed_routine: Some(ROUTINE),
        dry_run,
    }
}

fn list_charges() -> CallConnectedTool {
    CallConnectedTool {
        tool: "list_charges".to_owned(),
        arguments: serde_json::Map::new(),
    }
}

/// A code step of a running routine lists the declared apps its owner
/// connected and calls one of them for its run.
#[tokio::test]
async fn a_running_code_step_calls_a_declared_connected_app() {
    let (service, apps) = service(Some(RUN));
    let owner = owner();

    let listed = service.apps(caller(&owner, false), ROUTINE).await.unwrap();
    assert_eq!(listed, vec![app("stripe")]);

    let answer = service
        .call(caller(&owner, false), ROUTINE, "stripe", list_charges())
        .await
        .unwrap();
    assert_eq!(
        answer.structured_content,
        Some(serde_json::json!({"charges": []}))
    );
    assert_eq!(
        *apps.0.lock().unwrap(),
        vec![(RUN, "stripe".to_owned(), "list_charges".to_owned())]
    );
}

/// An app the routine doesn't declare, or one it declares that its owner
/// hasn't connected, is never called.
#[tokio::test]
async fn a_code_step_is_refused_an_undeclared_or_unconnected_app() {
    let (service, apps) = service(Some(RUN));
    let owner = owner();
    for key in ["github", "linear"] {
        assert!(matches!(
            service
                .call(caller(&owner, false), ROUTINE, key, list_charges())
                .await,
            Err(CodeModeError::NotFound)
        ));
        assert!(matches!(
            service.tools(caller(&owner, false), ROUTINE, key).await,
            Err(CodeModeError::NotFound)
        ));
    }
    assert!(apps.0.lock().unwrap().is_empty());
}

/// Only the routine's own credential, held by its owner while it runs,
/// reaches its apps: not another routine's, a session's or someone else's.
#[tokio::test]
async fn only_the_routines_running_code_reaches_its_apps() {
    let owner = owner();
    let someone = MacroUserIdStr::try_from_email("someone@example.com").unwrap();
    let (running, _) = service(Some(RUN));
    for refused in [
        RoutineCaller {
            user: &owner,
            signed_routine: None,
            dry_run: false,
        },
        RoutineCaller {
            user: &owner,
            signed_routine: Some(Uuid::from_u128(0x9)),
            dry_run: false,
        },
        caller(&someone, false),
    ] {
        assert!(matches!(
            running.apps(refused, ROUTINE).await,
            Err(CodeModeError::Forbidden)
        ));
    }
    let (idle, _) = service(None);
    assert!(matches!(
        idle.apps(caller(&owner, false), ROUTINE).await,
        Err(CodeModeError::Forbidden)
    ));
}

/// A dry run, which has no run in progress, lists the apps and their tools
/// but calls nothing.
#[tokio::test]
async fn a_dry_run_lists_apps_and_tools_and_calls_none() {
    let (service, apps) = service(None);
    let owner = owner();

    assert_eq!(
        service.apps(caller(&owner, true), ROUTINE).await.unwrap(),
        vec![app("stripe")]
    );
    assert_eq!(
        service
            .tools(caller(&owner, true), ROUTINE, "stripe")
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(matches!(
        service
            .call(caller(&owner, true), ROUTINE, "stripe", list_charges())
            .await,
        Err(CodeModeError::Invalid(_))
    ));
    assert!(apps.0.lock().unwrap().is_empty());
}
