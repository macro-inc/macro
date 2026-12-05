use super::*;
use crate::domain::connected_apps::ConnectedAppKind;
use serde_json::json;
use std::sync::Mutex;

fn teammate() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("teammate@agents.macro.invalid").unwrap()
}

fn person() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("person@example.com").unwrap()
}

/// Only [`teammate`] is a teammate.
struct OneTeammate;

#[async_trait]
impl Teammates for OneTeammate {
    async fn is_teammate(&self, user: &MacroUserIdStr<'static>) -> Result<bool, CodeModeError> {
        Ok(*user == teammate())
    }
}

/// Linear, with one tool, and a slow wiki that never lists in time.
#[derive(Default)]
struct Apps {
    calls: Mutex<Vec<(String, String)>>,
}

fn linear() -> ConnectedAppRef {
    ConnectedAppRef {
        kind: ConnectedAppKind::App,
        key: "linear".into(),
    }
}

#[async_trait]
impl OwnConnectedApps for Apps {
    async fn apps(&self, _: &MacroUserIdStr<'static>) -> Result<Vec<ConnectedApp>, CodeModeError> {
        Ok(vec![
            ConnectedApp {
                kind: ConnectedAppKind::App,
                key: "linear".into(),
                name: "Linear".into(),
            },
            ConnectedApp {
                kind: ConnectedAppKind::Custom,
                key: "wiki".into(),
                name: "Wiki".into(),
            },
        ])
    }

    async fn tools(
        &self,
        _: &MacroUserIdStr<'static>,
        app: &ConnectedAppRef,
    ) -> Result<Vec<ConnectedTool>, CodeModeError> {
        match app.kind {
            ConnectedAppKind::App => Ok(vec![ConnectedTool {
                name: "create_issue".into(),
                description: Some("Create a Linear issue".into()),
                input_schema: json!({"type": "object"}),
            }]),
            ConnectedAppKind::Custom => Err(CodeModeError::ConnectedAppUnreachable),
        }
    }

    async fn call(
        &self,
        user: &MacroUserIdStr<'static>,
        _: &ConnectedAppRef,
        call: CallConnectedTool,
    ) -> Result<ConnectedToolResult, CodeModeError> {
        self.calls
            .lock()
            .unwrap()
            .push((user.to_string(), call.tool));
        Ok(ConnectedToolResult {
            is_error: false,
            content: vec![json!({"type": "text", "text": "done"})],
            structured_content: None,
        })
    }
}

fn service(apps: Arc<Apps>) -> TeammateAppService {
    TeammateAppService::new(Arc::new(OneTeammate), apps)
}

#[tokio::test]
async fn a_teammate_calls_its_own_app_as_itself() {
    let apps = Arc::new(Apps::default());

    let result = service(apps.clone())
        .call(
            &teammate(),
            linear(),
            CallConnectedTool {
                tool: "create_issue".into(),
                arguments: serde_json::Map::new(),
            },
        )
        .await
        .unwrap();

    assert!(!result.is_error);
    assert_eq!(
        *apps.calls.lock().unwrap(),
        vec![(teammate().to_string(), "create_issue".to_owned())]
    );
}

#[tokio::test]
async fn a_person_is_refused_every_route() {
    let apps = Arc::new(Apps::default());
    let service = service(apps.clone());

    assert!(matches!(
        service.apps(&person()).await,
        Err(CodeModeError::Forbidden)
    ));
    assert!(matches!(
        service.tools(&person(), linear()).await,
        Err(CodeModeError::Forbidden)
    ));
    assert!(matches!(
        service
            .call(
                &person(),
                linear(),
                CallConnectedTool {
                    tool: "create_issue".into(),
                    arguments: serde_json::Map::new(),
                },
            )
            .await,
        Err(CodeModeError::Forbidden)
    ));
    assert!(matches!(
        service.search_tools(&person(), "issue").await,
        Err(CodeModeError::Forbidden)
    ));
    assert!(apps.calls.lock().unwrap().is_empty());
}

#[tokio::test]
async fn a_search_ranks_listed_tools_and_reports_an_app_it_could_not_list() {
    let found = service(Arc::new(Apps::default()))
        .search_tools(&teammate(), "linear issue")
        .await
        .unwrap();

    assert_eq!(found.matches.len(), 1);
    assert_eq!(found.matches[0].tool.name, "create_issue");
    assert_eq!(found.unsearched.len(), 1);
    assert_eq!(found.unsearched[0].key, "wiki");
}

/// A directory that is down.
struct DirectoryDown;

#[async_trait]
impl Teammates for DirectoryDown {
    async fn is_teammate(&self, _: &MacroUserIdStr<'static>) -> Result<bool, CodeModeError> {
        Err(CodeModeError::Unavailable)
    }
}

#[tokio::test]
async fn an_outage_on_a_teammate_route_says_so_in_its_own_words() {
    let service = TeammateAppService::new(Arc::new(DirectoryDown), Arc::new(Apps::default()));

    let failed = service.apps(&teammate()).await;

    assert!(matches!(
        failed,
        Err(CodeModeError::TeammateAppsUnavailable)
    ));
    assert_eq!(
        CodeModeError::TeammateAppsUnavailable.to_string(),
        "the teammate's connected apps are unavailable; try again later"
    );
}
