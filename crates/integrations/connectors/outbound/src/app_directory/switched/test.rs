use super::*;
use connectors_core::discovery::Availability;
use macro_user_id::cowlike::CowLike as _;
use std::sync::atomic::{AtomicUsize, Ordering};

const IN_OUTAGE: &str = "macro|outage@example.com";
const LIVE: &str = "macro|live@example.com";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

/// The switch is on for [`IN_OUTAGE`] only.
struct FakeOutage;

#[async_trait::async_trait]
impl PipedreamOutage for FakeOutage {
    async fn in_outage(&self, user: &MacroUserIdStr<'static>) -> bool {
        user.as_ref() == IN_OUTAGE
    }
}

/// A directory of one app with two pages, counting its calls.
struct OneApp {
    slug: &'static str,
    availability: Availability,
    calls: Arc<AtomicUsize>,
}

impl OneApp {
    fn new(slug: &'static str, availability: Availability) -> (Arc<Self>, Arc<AtomicUsize>) {
        let calls = Arc::new(AtomicUsize::new(0));
        let directory = Arc::new(Self {
            slug,
            availability,
            calls: calls.clone(),
        });
        (directory, calls)
    }

    fn app(&self) -> CatalogApp {
        CatalogApp {
            id: app(self.slug),
            name: self.slug.to_owned(),
            description: None,
            icon_url: None,
            categories: Vec::new(),
            products: Vec::new(),
            surfaces: None,
            availability: self.availability,
            provider: connectors_core::models::Provider::Pipedream,
        }
    }
}

#[async_trait::async_trait]
impl AppDirectory for OneApp {
    async fn search(
        &self,
        _user: &MacroUserIdStr<'static>,
        _search: Option<&str>,
        cursor: Option<&str>,
        _limit: u32,
    ) -> Result<CatalogPage, Report> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(CatalogPage {
            apps: vec![self.app()],
            next_cursor: cursor.is_none().then(|| "2".to_owned()),
            incomplete: false,
        })
    }

    async fn retrieve(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Option<CatalogApp>, Report> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Some(self.app()))
    }

    async fn tools(
        &self,
        _user: &MacroUserIdStr<'static>,
        _app: &ConnectorId,
    ) -> Result<Vec<AppTool>, Report> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Vec::new())
    }

    async fn unavailable(
        &self,
        _user: &MacroUserIdStr<'static>,
    ) -> Result<BTreeSet<ConnectorId>, Report> {
        Ok(match self.availability {
            Availability::Available => BTreeSet::new(),
            Availability::TemporarilyUnavailable => [app(self.slug)].into(),
        })
    }
}

fn ids(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

#[tokio::test]
async fn the_switch_picks_the_directory_per_user_and_never_asks_the_live_one_in_an_outage() {
    let (live, live_calls) = OneApp::new("live_app", Availability::Available);
    let (offline, _) = OneApp::new("gmail", Availability::TemporarilyUnavailable);
    let switched = SwitchedAppDirectory::new(Some(live), offline, FakeOutage);

    let in_outage = switched
        .search(&user(IN_OUTAGE), None, None, 20)
        .await
        .unwrap();
    let unavailable = switched.unavailable(&user(IN_OUTAGE)).await.unwrap();
    assert_eq!(live_calls.load(Ordering::SeqCst), 0);
    let live_page = switched.search(&user(LIVE), None, None, 20).await.unwrap();

    assert_eq!(ids(&in_outage), vec!["gmail"]);
    assert_eq!(in_outage.next_cursor.as_deref(), Some("offline:2"));
    assert_eq!(unavailable, [app("gmail")].into());
    assert_eq!(ids(&live_page), vec!["live_app"]);
    assert_eq!(live_page.next_cursor.as_deref(), Some("2"));
    assert!(switched.unavailable(&user(LIVE)).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_offline_cursor_stays_offline_whatever_the_switch_says_now() {
    let (live, live_calls) = OneApp::new("live_app", Availability::Available);
    let (offline, _) = OneApp::new("gmail", Availability::TemporarilyUnavailable);
    let switched = SwitchedAppDirectory::new(Some(live), offline, FakeOutage);

    let page = switched
        .search(&user(LIVE), None, Some("offline:2"), 20)
        .await
        .unwrap();

    assert_eq!(ids(&page), vec!["gmail"]);
    assert_eq!(page.next_cursor, None);
    assert_eq!(live_calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn without_the_hosted_directory_it_is_always_offline() {
    let (offline, _) = OneApp::new("gmail", Availability::TemporarilyUnavailable);
    let switched = SwitchedAppDirectory::new(None, offline, FakeOutage);

    let page = switched.search(&user(LIVE), None, None, 20).await.unwrap();
    let gmail = switched.retrieve(&user(LIVE), &app("gmail")).await.unwrap();

    assert_eq!(ids(&page), vec!["gmail"]);
    assert_eq!(
        gmail.map(|gmail| gmail.availability),
        Some(Availability::TemporarilyUnavailable)
    );
}
