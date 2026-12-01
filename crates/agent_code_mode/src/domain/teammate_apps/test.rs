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

fn owner() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from_email("owner@example.com").unwrap()
}

/// Only [`teammate`] is a teammate, owned by [`owner`].
struct OneTeammate;

#[async_trait]
impl Teammates for OneTeammate {
    async fn teammate(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> Result<Option<Teammate>, CodeModeError> {
        Ok((*user == teammate()).then(|| Teammate {
            owner: Some(owner()),
        }))
    }
}

/// Every teammate's stdio servers, in memory.
#[derive(Default)]
struct Stdio(Mutex<Vec<(String, StdioServer)>>);

#[async_trait]
impl StdioServers for Stdio {
    async fn list(
        &self,
        agent: &MacroUserIdStr<'static>,
    ) -> Result<Vec<StdioServer>, CodeModeError> {
        Ok(self
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|(held, _)| *held == agent.to_string())
            .map(|(_, server)| server.clone())
            .collect())
    }

    async fn report(
        &self,
        agent: &MacroUserIdStr<'static>,
        catalog: &[StdioCatalogEntry],
    ) -> Result<Vec<StdioServer>, CodeModeError> {
        {
            let mut held = self.0.lock().unwrap();
            let before = held.clone();
            held.retain(|(owner, _)| *owner != agent.to_string());
            for entry in catalog {
                let enabled = before.iter().any(|(owner, server)| {
                    *owner == agent.to_string()
                        && server.name == entry.name
                        && server.description == entry.description
                        && server.enabled
                });
                held.push((
                    agent.to_string(),
                    StdioServer {
                        name: entry.name.clone(),
                        description: entry.description.clone(),
                        enabled,
                    },
                ));
            }
        }
        self.list(agent).await
    }

    async fn set_enabled(
        &self,
        agent: &MacroUserIdStr<'static>,
        name: &StdioServerName,
        enabled: bool,
    ) -> Result<bool, CodeModeError> {
        let mut held = self.0.lock().unwrap();
        let found = held
            .iter_mut()
            .find(|(owner, server)| *owner == agent.to_string() && server.name == *name);
        Ok(found.map(|(_, server)| server.enabled = enabled).is_some())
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
    TeammateAppService::new(Arc::new(OneTeammate), apps, Arc::new(Stdio::default()))
}

fn entry(name: &str) -> StdioCatalogEntry {
    StdioCatalogEntry {
        name: StdioServerName::try_new(name.to_owned()).unwrap(),
        description: format!("{name} server"),
    }
}

/// The teammate's path segment, as the owner's routes take it.
fn account() -> String {
    teammate().to_string()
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

#[tokio::test]
async fn an_owner_turns_on_a_server_the_teammates_image_reported_and_it_survives_a_report() {
    let service = service(Arc::new(Apps::default()));
    service
        .report_stdio_catalog(
            &teammate(),
            StdioCatalog {
                catalog: vec![entry("github"), entry("sqlite")],
            },
        )
        .await
        .unwrap();

    service
        .set_teammate_stdio_server(
            &owner(),
            &account(),
            "sqlite",
            SetStdioServer { enabled: true },
        )
        .await
        .unwrap();
    let reported = service
        .report_stdio_catalog(
            &teammate(),
            StdioCatalog {
                catalog: vec![entry("sqlite")],
            },
        )
        .await
        .unwrap();

    assert_eq!(reported.len(), 1);
    assert!(reported[0].enabled);
    assert_eq!(
        service.own_stdio_servers(&teammate()).await.unwrap(),
        reported
    );
}

#[tokio::test]
async fn only_the_owner_manages_a_teammates_stdio_servers() {
    let service = service(Arc::new(Apps::default()));
    service
        .report_stdio_catalog(
            &teammate(),
            StdioCatalog {
                catalog: vec![entry("sqlite")],
            },
        )
        .await
        .unwrap();

    assert!(matches!(
        service.teammate_stdio_servers(&person(), &account()).await,
        Err(CodeModeError::NotFound)
    ));
    assert!(matches!(
        service
            .set_teammate_stdio_server(
                &person(),
                &account(),
                "sqlite",
                SetStdioServer { enabled: true },
            )
            .await,
        Err(CodeModeError::NotFound)
    ));
    assert!(matches!(
        service
            .set_teammate_stdio_server(
                &owner(),
                &account(),
                "not-in-the-catalog",
                SetStdioServer { enabled: true },
            )
            .await,
        Err(CodeModeError::NotFound)
    ));
    assert!(matches!(
        service.own_stdio_servers(&person()).await,
        Err(CodeModeError::Forbidden)
    ));
    assert!(!service.own_stdio_servers(&teammate()).await.unwrap()[0].enabled);
}

#[tokio::test]
async fn a_catalog_naming_a_server_twice_is_refused() {
    let refused = service(Arc::new(Apps::default()))
        .report_stdio_catalog(
            &teammate(),
            StdioCatalog {
                catalog: vec![entry("sqlite"), entry("sqlite")],
            },
        )
        .await;

    assert!(matches!(refused, Err(CodeModeError::Invalid(_))));
}

#[test]
fn a_stdio_server_name_is_lowercase_letters_digits_and_hyphens() {
    assert!(StdioServerName::try_new("github-2".to_owned()).is_ok());
    for bad in ["", "GitHub", "a b", "../x", &"a".repeat(41)] {
        assert!(StdioServerName::try_new(bad.to_owned()).is_err(), "{bad}");
    }
}

/// A directory that is down.
struct DirectoryDown;

#[async_trait]
impl Teammates for DirectoryDown {
    async fn teammate(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> Result<Option<Teammate>, CodeModeError> {
        Err(CodeModeError::Unavailable)
    }
}

#[tokio::test]
async fn an_outage_on_a_teammate_route_says_so_in_its_own_words() {
    let service = TeammateAppService::new(
        Arc::new(DirectoryDown),
        Arc::new(Apps::default()),
        Arc::new(Stdio::default()),
    );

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
