use super::*;
use crate::domain::models::{ConnectStep, ConnectingFor};
use crate::domain::service::ConnectionManagementService as _;
use crate::fake::{FakeConnection, FakeConnectors};
use macro_user_id::cowlike::CowLike as _;
use std::sync::Mutex;

/// A directory of `linear` and `notion`, each advertising `tool_count`
/// tools, that remembers what it was searched with.
struct FakeDirectory {
    tool_count: usize,
    searches: Mutex<Vec<(Option<String>, u32)>>,
}

impl FakeDirectory {
    fn new(tool_count: usize) -> Arc<Self> {
        Arc::new(Self {
            tool_count,
            searches: Mutex::new(Vec::new()),
        })
    }
}

fn catalog_app(slug: &str) -> CatalogApp {
    CatalogApp {
        id: ConnectorId::parse(slug).unwrap(),
        name: slug.to_uppercase(),
        description: None,
        icon_url: None,
        categories: Vec::new(),
    }
}

#[async_trait::async_trait]
impl AppDirectory for FakeDirectory {
    async fn search(
        &self,
        _user: &MacroUserIdStr<'static>,
        search: Option<&str>,
        _cursor: Option<&str>,
        limit: u32,
    ) -> Result<CatalogPage, rootcause::Report> {
        self.searches
            .lock()
            .unwrap()
            .push((search.map(str::to_owned), limit));
        Ok(CatalogPage {
            apps: vec![catalog_app("linear"), catalog_app("notion")],
            next_cursor: None,
        })
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, rootcause::Report> {
        Ok(["linear", "notion"]
            .contains(&app.as_str())
            .then(|| catalog_app(app.as_str())))
    }

    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Vec<AppTool>, rootcause::Report> {
        Ok((0..self.tool_count)
            .map(|index| AppTool {
                name: format!("{app}_{index}"),
                description: String::new(),
            })
            .collect())
    }
}

fn user(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(&format!("macro|{name}@example.com"))
        .unwrap()
        .into_owned()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn catalog(
    fake: &FakeConnectors,
    directory: Arc<FakeDirectory>,
) -> Catalog<crate::domain::service::Connectors> {
    Catalog::new(directory, fake.build())
}

#[tokio::test]
async fn inspect_reports_a_held_app_as_connected() {
    let owner = user("owner");
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_connection(&owner, FakeConnection::app("linear"));

    let details = catalog(&fake, FakeDirectory::new(2))
        .inspect(&owner, &app("linear"))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(details.status, Status::Connected);
    assert_eq!(details.tools.len(), 2);
    assert!(!details.tools_truncated);
}

#[tokio::test]
async fn inspect_takes_status_from_the_rules_not_from_a_row() {
    let owner = user("owner");
    let stranger = user("stranger");
    let fake = FakeConnectors::new()
        .with_catalog_app("linear")
        .with_catalog_app("notion")
        .with_connection(&owner, FakeConnection::app("linear").disabled())
        .with_connection(&stranger, FakeConnection::app("notion"));
    let catalog = catalog(&fake, FakeDirectory::new(1));

    let disabled = catalog.inspect(&owner, &app("linear")).await.unwrap();
    let not_held = catalog.inspect(&owner, &app("notion")).await.unwrap();

    assert_eq!(
        disabled.map(|details| details.status),
        Some(Status::Disabled)
    );
    assert_eq!(
        not_held.map(|details| details.status),
        Some(Status::NotConnected)
    );
}

#[tokio::test]
async fn inspect_answers_none_for_an_app_the_catalog_lacks() {
    let fake = FakeConnectors::new();

    let details = catalog(&fake, FakeDirectory::new(1))
        .inspect(&user("owner"), &app("figma"))
        .await
        .unwrap();

    assert_eq!(details, None);
}

#[tokio::test]
async fn inspect_truncates_long_tool_lists() {
    let fake = FakeConnectors::new();

    let details = catalog(&fake, FakeDirectory::new(MAX_TOOLS + 5))
        .inspect(&user("owner"), &app("linear"))
        .await
        .unwrap()
        .unwrap();

    assert_eq!(details.tools.len(), MAX_TOOLS);
    assert!(details.tools_truncated);
}

#[tokio::test]
async fn search_trims_the_query_and_clamps_the_page_size() {
    let fake = FakeConnectors::new();
    let directory = FakeDirectory::new(0);
    let catalog = catalog(&fake, directory.clone());
    let owner = user("owner");

    catalog
        .search(&owner, Some("  "), None, None)
        .await
        .unwrap();
    catalog
        .search(&owner, Some(" lin "), None, Some(500))
        .await
        .unwrap();
    catalog.search(&owner, None, None, Some(0)).await.unwrap();

    assert_eq!(
        *directory.searches.lock().unwrap(),
        vec![
            (None, DEFAULT_PAGE_SIZE),
            (Some("lin".to_owned()), MAX_PAGE_SIZE),
            (None, 1),
        ]
    );
}

// Rule 10: Connect's catalog for a user on Connect while the directory is down.

/// How a scripted directory answers.
#[derive(Clone, Copy)]
enum Answer {
    /// A page of these apps.
    Apps(&'static [&'static str]),
    /// An error, as a refused or failed request.
    Fails,
    /// Never: a directory that keeps the caller waiting.
    Hangs,
    /// An answer that does not decode, which the adapter reports as an error.
    Garbage,
}

/// A directory that answers every read as scripted and counts its reads.
struct ScriptedDirectory {
    answer: Answer,
    reads: Mutex<Vec<Option<String>>>,
}

impl ScriptedDirectory {
    fn new(answer: Answer) -> Arc<Self> {
        Arc::new(Self {
            answer,
            reads: Mutex::new(Vec::new()),
        })
    }

    fn reads(&self) -> usize {
        self.reads.lock().unwrap().len()
    }

    async fn answer(&self, cursor: Option<&str>) -> Result<Vec<CatalogApp>, rootcause::Report> {
        self.reads.lock().unwrap().push(cursor.map(str::to_owned));
        match self.answer {
            Answer::Apps(slugs) => Ok(slugs.iter().copied().map(catalog_app).collect()),
            Answer::Fails => Err(rootcause::report!("the directory answered 503")),
            Answer::Hangs => std::future::pending().await,
            Answer::Garbage => Err(rootcause::report!("the directory's answer did not decode")),
        }
    }
}

#[async_trait::async_trait]
impl AppDirectory for ScriptedDirectory {
    async fn search(
        &self,
        _user: &MacroUserIdStr<'static>,
        _search: Option<&str>,
        cursor: Option<&str>,
        _limit: u32,
    ) -> Result<CatalogPage, rootcause::Report> {
        Ok(CatalogPage {
            apps: self.answer(cursor).await?,
            next_cursor: None,
        })
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, rootcause::Report> {
        Ok(self
            .answer(None)
            .await?
            .into_iter()
            .find(|entry| entry.id == *app))
    }

    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        app: &ConnectorId,
    ) -> Result<Vec<AppTool>, rootcause::Report> {
        self.answer(None).await?;
        Ok(vec![AppTool {
            name: format!("{app}_tool"),
            description: String::new(),
        }])
    }
}

fn flagged() -> MacroUserIdStr<'static> {
    user("flagged")
}

fn unflagged() -> MacroUserIdStr<'static> {
    user("unflagged")
}

fn unreadable() -> MacroUserIdStr<'static> {
    user("unreadable")
}

fn with_connect(
    directory: &Arc<ScriptedDirectory>,
    connect: &Arc<ScriptedDirectory>,
) -> DirectoryWithConnect<crate::fake::FakeMacroConnectEnabledFlag> {
    let flags = [
        (flagged(), Ok(true)),
        (unflagged(), Ok(false)),
        (unreadable(), Err("flag service unreachable".to_owned())),
    ];
    DirectoryWithConnect::new(
        directory.clone(),
        connect.clone(),
        crate::fake::FakeMacroConnectEnabledFlag(flags.into_iter().collect()),
    )
}

fn listed(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

const CONNECT_APPS: &[&str] = &["google_drive", "linear"];

#[test]
fn route_sends_a_flagged_first_page_to_the_directory_with_connect_behind_it() {
    assert_eq!(
        route(MacroConnectEnabledFlag::On, None),
        Route::Directory { falls_back: true }
    );
    assert_eq!(
        route(MacroConnectEnabledFlag::On, Some("connect:20")),
        Route::Connect
    );
    assert_eq!(
        route(MacroConnectEnabledFlag::On, Some("directory-page-2")),
        Route::Directory { falls_back: false }
    );
    assert_eq!(
        route(MacroConnectEnabledFlag::Off, None),
        Route::Directory { falls_back: false }
    );
    assert_eq!(
        route(MacroConnectEnabledFlag::Off, Some("connect:20")),
        Route::Directory { falls_back: false }
    );
}

#[tokio::test]
async fn a_working_directory_answers_and_connect_is_never_asked() {
    let directory = ScriptedDirectory::new(Answer::Apps(&["notion"]));
    let connect = ScriptedDirectory::new(Answer::Apps(CONNECT_APPS));

    let page = with_connect(&directory, &connect)
        .search(&flagged(), None, None, 20)
        .await
        .unwrap();

    assert_eq!(listed(&page), ["notion"]);
    assert_eq!(connect.reads(), 0);
}

#[tokio::test]
async fn a_failing_directory_lists_connects_apps_to_a_flagged_user() {
    for answer in [Answer::Fails, Answer::Garbage] {
        let directory = ScriptedDirectory::new(answer);
        let connect = ScriptedDirectory::new(Answer::Apps(CONNECT_APPS));

        let page = with_connect(&directory, &connect)
            .search(&flagged(), Some("lin"), None, 20)
            .await
            .unwrap();

        assert_eq!(listed(&page), CONNECT_APPS);
    }
}

#[tokio::test(start_paused = true)]
async fn a_directory_past_its_deadline_lists_connects_apps_to_a_flagged_user() {
    let directory = ScriptedDirectory::new(Answer::Hangs);
    let connect = ScriptedDirectory::new(Answer::Apps(CONNECT_APPS));
    let started = tokio::time::Instant::now();

    let page = with_connect(&directory, &connect)
        .search(&flagged(), None, None, 20)
        .await
        .unwrap();

    assert_eq!(listed(&page), CONNECT_APPS);
    assert_eq!(started.elapsed(), DIRECTORY_DEADLINE);
}

#[tokio::test]
async fn an_unflagged_user_gets_the_directorys_failure_and_none_of_connects_apps() {
    for user in [unflagged(), unreadable()] {
        let directory = ScriptedDirectory::new(Answer::Fails);
        let connect = ScriptedDirectory::new(Answer::Apps(CONNECT_APPS));
        let catalog = with_connect(&directory, &connect);

        assert!(catalog.search(&user, None, None, 20).await.is_err());
        assert!(catalog.retrieve(&user, &app("linear")).await.is_err());
        assert!(catalog.tools(&user, &app("linear")).await.is_err());
        assert_eq!(connect.reads(), 0);
    }
}

#[tokio::test(start_paused = true)]
async fn an_unflagged_user_waits_on_a_slow_directory_as_before() {
    let directory = ScriptedDirectory::new(Answer::Hangs);
    let connect = ScriptedDirectory::new(Answer::Apps(CONNECT_APPS));
    let catalog = with_connect(&directory, &connect);

    let waited = tokio::time::timeout(
        DIRECTORY_DEADLINE * 4,
        catalog.search(&unflagged(), None, None, 20),
    )
    .await;

    assert!(
        waited.is_err(),
        "the unflagged read should still be waiting"
    );
    assert_eq!(connect.reads(), 0);
}

#[tokio::test]
async fn connect_failing_too_returns_the_directorys_failure() {
    let directory = ScriptedDirectory::new(Answer::Fails);
    let connect = ScriptedDirectory::new(Answer::Fails);

    let error = with_connect(&directory, &connect)
        .search(&flagged(), None, None, 20)
        .await
        .unwrap_err();

    assert!(format!("{error:?}").contains("the directory answered 503"));
    assert_eq!(connect.reads(), 1);
}

#[tokio::test]
async fn a_page_of_connects_catalog_goes_straight_to_connect() {
    let directory = ScriptedDirectory::new(Answer::Apps(&["notion"]));
    let connect = ScriptedDirectory::new(Answer::Apps(CONNECT_APPS));

    with_connect(&directory, &connect)
        .search(&flagged(), None, Some("connect:20"), 20)
        .await
        .unwrap();

    assert_eq!(directory.reads(), 0);
    assert_eq!(
        *connect.reads.lock().unwrap(),
        vec![Some("connect:20".to_owned())]
    );
}

#[tokio::test]
async fn a_later_page_of_the_directory_never_falls_back() {
    let directory = ScriptedDirectory::new(Answer::Fails);
    let connect = ScriptedDirectory::new(Answer::Apps(CONNECT_APPS));

    let answer = with_connect(&directory, &connect)
        .search(&flagged(), None, Some("directory-page-2"), 20)
        .await;

    assert!(answer.is_err());
    assert_eq!(connect.reads(), 0);
}

#[tokio::test]
async fn a_flagged_user_inspects_a_connect_app_while_the_directory_is_down() {
    let owner = flagged();
    let fake = FakeConnectors::new()
        .with_connect_app("linear", true)
        .with_macro_connect_enabled(&owner);
    let directory = ScriptedDirectory::new(Answer::Fails);
    let connect = ScriptedDirectory::new(Answer::Apps(CONNECT_APPS));
    let connectors = fake.build();
    let catalog = Catalog::new(
        Arc::new(with_connect(&directory, &connect)),
        connectors.clone(),
    );

    let browsed = catalog.search(&owner, None, None, None).await.unwrap();
    let details = catalog
        .inspect(&owner, &app("linear"))
        .await
        .unwrap()
        .unwrap();
    let step = connectors
        .start_connect(
            &owner,
            &ConnectorKey::App(details.app.id.clone()),
            ConnectingFor::Themselves,
        )
        .await
        .unwrap();

    assert_eq!(listed(&browsed), CONNECT_APPS);
    assert_eq!(details.status, Status::NotConnected);
    let ConnectStep::OpenUrl(page) = step else {
        panic!("expected a consent page, got {step:?}");
    };
    assert!(page.as_str().contains("source=Connect"), "{page}");
}
