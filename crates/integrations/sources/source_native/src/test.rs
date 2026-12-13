use super::*;
use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::routing::post;
use integrations_core::models::ConnectRedirect;
use integrations_outbound::guarded_http::AddressPolicy;
use integrations_outbound::mcp_servers::fake_oauth::{AUTHORIZE, FakeOAuth, granted};
use integrations_outbound::mcp_servers::memory_store::MemoryStore;
use integrations_outbound::mcp_servers::models::StoredCredentials;
use integrations_outbound::overlays::FakeOverlays;
use macro_user_id::cowlike::CowLike;
use std::sync::Mutex;
use tokio::sync::oneshot;

const APP: &str = "https://app.example.com";
const LINK: Uuid = Uuid::from_u128(1);
/// A built-in vendor server's address.
const LINEAR: &str = "https://mcp.linear.app/mcp";
/// A server a user added by URL: the custom source's.
const WIKI: &str = "https://wiki.example.com/mcp";

/// One user's link, in the state a test sets, recording the links unlinked.
struct FakeLink {
    state: Mutex<LinkToken>,
    unlinked: Mutex<Vec<Uuid>>,
}

#[async_trait::async_trait]
impl GithubAccountLink for FakeLink {
    async fn token(&self, _user: &MacroUserIdStr<'static>) -> Result<LinkToken, Report> {
        Ok(self.state.lock().unwrap().clone())
    }

    async fn unlink(&self, _user: &MacroUserIdStr<'static>, link_id: Uuid) -> Result<(), Report> {
        self.unlinked.lock().unwrap().push(link_id);
        let mut state = self.state.lock().unwrap();
        if state.link_id() == Some(link_id) {
            *state = LinkToken::NotLinked;
        }
        Ok(())
    }
}

/// A link service that is down.
struct BrokenLink;

#[async_trait::async_trait]
impl GithubAccountLink for BrokenLink {
    async fn token(&self, _user: &MacroUserIdStr<'static>) -> Result<LinkToken, Report> {
        Err(rootcause::report!("authentication service unavailable"))
    }

    async fn unlink(&self, _user: &MacroUserIdStr<'static>, _link_id: Uuid) -> Result<(), Report> {
        Err(rootcause::report!("authentication service unavailable"))
    }
}

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned()
}

fn github() -> ConnectorKey {
    github_key()
}

fn http() -> McpHttp {
    McpHttp::new(AddressPolicy::AnyAddress).unwrap()
}

struct Fixture {
    link: Arc<FakeLink>,
    store: Arc<MemoryStore>,
    oauth: Arc<FakeOAuth>,
    source: NativeSource<MemoryStore, FakeOAuth>,
}

fn linked(state: LinkToken, rows: Vec<McpServerRecord>) -> Fixture {
    with(state, rows, Overlays::default(), FakeOAuth::default())
}

/// The built-in directory: Linear (two slugs at one server) and GitHub.
fn built_in() -> Overlays {
    Overlays::new(
        [
            ("linear", LINEAR),
            ("linear_projects", LINEAR),
            ("github", GITHUB_MCP_SERVER_URL),
        ]
        .into_iter()
        .map(|(slug, server)| (ConnectorId::parse(slug).unwrap(), url(server))),
    )
}

fn shipped() -> ShippedMetadata {
    ShippedMetadata::parse(
        r#"{
            "github": {"name": "GitHub", "categories": []},
            "linear": {"name": "Linear", "description": "Issue tracking.", "icon_url": "https://linear.app/icon.png", "categories": ["Productivity"]}
        }"#,
    )
    .unwrap()
}

fn with(
    state: LinkToken,
    rows: Vec<McpServerRecord>,
    overlays: Overlays,
    oauth: FakeOAuth,
) -> Fixture {
    let link = Arc::new(FakeLink {
        state: Mutex::new(state),
        unlinked: Mutex::new(Vec::new()),
    });
    let store = Arc::new(MemoryStore::holding(rows));
    let oauth = Arc::new(oauth);
    let source = NativeSource::new(
        link.clone(),
        store.clone(),
        oauth.clone(),
        http(),
        Arc::new(FakeOverlays(overlays)),
        Arc::new(shipped()),
        &Url::parse(APP).unwrap(),
    )
    .unwrap();
    Fixture {
        link,
        store,
        oauth,
        source,
    }
}

fn url(url: &str) -> ServerUrl {
    ServerUrl::parse(url).unwrap()
}

fn server(address: &str) -> ConnectorKey {
    ConnectorKey::Server(url(address))
}

fn source_app(id: &str) -> SourceAppId {
    SourceAppId::parse(id).unwrap()
}

fn toggle_row(url: &str, name: &str, enabled: bool) -> McpServerRecord {
    McpServerRecord {
        icon_url: None,
        user_id: user(),
        url: url.to_owned(),
        server_name: name.to_owned(),
        credentials: None,
        static_auth: None,
        enabled,
    }
}

impl Fixture {
    async fn connect(
        &self,
        key: &ConnectorKey,
        connecting: ConnectingFor,
    ) -> Result<ConnectStep, Report> {
        let app = match key {
            ConnectorKey::App(app) => Some(SourceAppId::from(app)),
            ConnectorKey::Server(_) => None,
        };
        let target = match (key, &app) {
            (ConnectorKey::Server(url), _) => ConnectTarget::Server(url),
            (_, Some(app)) => ConnectTarget::App(app),
            (ConnectorKey::App(_), None) => unreachable!(),
        };
        self.source
            .connect(ConnectRequest {
                user: &user(),
                target,
                connecting,
            })
            .await
    }

    async fn set_enabled(&self, key: &ConnectorKey, enabled: bool) -> Result<(), Report> {
        self.source
            .update(&user(), key, &ConnectionChange::Enabled(enabled))
            .await
    }

    async fn rename(&self, key: &ConnectorKey, name: &str) -> Result<(), Report> {
        self.source
            .update(&user(), key, &ConnectionChange::Name(name.to_owned()))
            .await
    }

    async fn remove(&self, key: &ConnectorKey) -> Result<Removal, Report> {
        self.source
            .remove(&user(), key, RemoveMode::MustRevoke)
            .await
    }

    async fn returned(&self) -> Result<Option<Finished>, Report> {
        self.source
            .finish(Finish::Returned {
                user: &user(),
                app: &github_app(),
            })
            .await
    }
}

fn refusal(error: &Report) -> Option<&SourceRefusal> {
    error.downcast_current_context::<SourceRefusal>()
}

#[tokio::test]
async fn an_unlinked_user_holds_nothing() {
    let fixture = linked(LinkToken::NotLinked, Vec::new());

    assert!(
        fixture
            .source
            .connections(&user())
            .await
            .unwrap()
            .is_empty()
    );
}

/// A working link is GitHub, connected, enabled under GitHub's name until
/// the user changes either.
#[tokio::test]
async fn a_working_link_is_github() {
    let fixture = linked(
        LinkToken::Working {
            link_id: LINK,
            token: "token".to_owned(),
        },
        Vec::new(),
    );

    let connections = fixture.source.connections(&user()).await.unwrap();

    assert_eq!(connections.len(), 1);
    let connection = &connections[0];
    assert_eq!(connection.apps, [github_app()]);
    assert_eq!(connection.key, github());
    assert_eq!(connection.name, "GitHub");
    assert!(connection.enabled);
    assert_eq!(
        connection.grant,
        integrations_core::ports::GrantState::Working
    );
    assert!(connection.mcp.is_some());
    assert!(connection.api.is_none());
}

/// A link whose token GitHub no longer accepts is held but not authorized,
/// which the resolver reports as needing reauthorization (rule 8).
#[tokio::test]
async fn a_link_github_refuses_is_held_but_not_authorized() {
    let fixture = linked(LinkToken::NeedsReauth { link_id: LINK }, Vec::new());

    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);

    assert_eq!(connection.grant, integrations_core::ports::GrantState::Dead);
    let error = connection.mcp.unwrap().upstream().await.unwrap_err();
    assert_eq!(refusal(&error), Some(&SourceRefusal::NeedsReauth(github())));
}

/// The toggle and name stay where they always were: a row at GitHub's
/// address, in whatever spelling it was stored.
#[tokio::test]
async fn the_stored_toggle_and_name_apply() {
    let fixture = linked(
        LinkToken::Working {
            link_id: LINK,
            token: "token".to_owned(),
        },
        vec![toggle_row(
            &format!("{GITHUB_MCP_SERVER_URL}/"),
            "Work GitHub",
            false,
        )],
    );

    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);

    assert_eq!(connection.name, "Work GitHub");
    assert!(!connection.enabled);
}

#[tokio::test]
async fn a_failed_link_read_is_an_error() {
    let source = NativeSource::new(
        Arc::new(BrokenLink),
        Arc::new(MemoryStore::default()),
        Arc::new(FakeOAuth::default()),
        http(),
        Arc::new(FakeOverlays(Overlays::default())),
        Arc::new(shipped()),
        &Url::parse(APP).unwrap(),
    )
    .unwrap();

    assert!(source.connections(&user()).await.is_err());
}

/// The proxy stamps the link's token onto calls to GitHub's MCP server.
#[tokio::test]
async fn the_proxy_gets_the_links_token() {
    let fixture = linked(
        LinkToken::Working {
            link_id: LINK,
            token: "token".to_owned(),
        },
        Vec::new(),
    );
    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);

    let upstream = connection.mcp.unwrap().upstream().await.unwrap();

    assert_eq!(upstream.url().as_str(), GITHUB_MCP_SERVER_URL);
    assert_eq!(upstream.bearer(), Some("token"));
}

/// Dialing in process sends the link's token as the bearer.
#[tokio::test]
async fn dialing_sends_the_links_token() {
    let (sender, received) = oneshot::channel();
    let sender = Arc::new(Mutex::new(Some(sender)));
    let router = Router::new().route(
        "/mcp",
        post(move |headers: HeaderMap| async move {
            let authorization = headers
                .get(http::header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            if let Some(sender) = sender.lock().unwrap().take() {
                let _ = sender.send(authorization);
            }
            StatusCode::UNAUTHORIZED
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });

    let fixture = linked(
        LinkToken::Working {
            link_id: LINK,
            token: "token".to_owned(),
        },
        Vec::new(),
    );
    let source = fixture
        .source
        .with_server(Url::parse(&format!("http://127.0.0.1:{port}/mcp")).unwrap());
    let connection = source.connections(&user()).await.unwrap().remove(0);

    assert!(connection.mcp.unwrap().dial().await.is_err());
    assert_eq!(received.await.unwrap().as_deref(), Some("Bearer token"));
}

#[tokio::test]
async fn the_link_serves_github_as_mcp_only() {
    let fixture = linked(LinkToken::NotLinked, Vec::new());

    let info = fixture.source.info();
    assert_eq!(info.id.as_str(), "native");
    assert_eq!(info.provider.key, "macro");
    assert_eq!(info.provider.name, "Macro");
    assert!(!info.provider.third_party);

    let apps = fixture.source.apps().await.unwrap();
    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].id.as_str(), "github");
    assert_eq!(apps[0].endpoints, [EndpointName::mcp()].into());
    assert_eq!(apps[0].name.as_deref(), Some("GitHub"));
}

/// Connecting opens the app's page that starts the account link.
#[tokio::test]
async fn connecting_github_opens_the_link_page() {
    let fixture = linked(LinkToken::NotLinked, Vec::new());

    let step = fixture
        .connect(&github(), ConnectingFor::Themselves)
        .await
        .unwrap();

    assert_eq!(
        step,
        ConnectStep::OpenUrl(Url::parse("https://app.example.com/app/connect/github").unwrap())
    );
}

/// The link page links whoever is signed in, so a managed account can't be
/// connected from here.
#[tokio::test]
async fn a_managed_account_is_refused() {
    let fixture = linked(LinkToken::NotLinked, Vec::new());

    let error = fixture
        .connect(&github(), ConnectingFor::ManagedAccount)
        .await
        .unwrap_err();

    assert_eq!(refusal(&error), Some(&SourceRefusal::SignedInAccountOnly));
}

/// Counts the ERROR events emitted while it is the default subscriber;
/// spans are accepted and otherwise ignored.
#[derive(Default)]
struct ErrorCounter {
    errors: std::sync::atomic::AtomicUsize,
    spans: std::sync::atomic::AtomicU64,
}

impl tracing::Subscriber for ErrorCounter {
    fn enabled(&self, _: &tracing::Metadata<'_>) -> bool {
        true
    }
    fn new_span(&self, _: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        let next = self
            .spans
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        tracing::span::Id::from_u64(next + 1)
    }
    fn record(&self, _: &tracing::span::Id, _: &tracing::span::Record<'_>) {}
    fn record_follows_from(&self, _: &tracing::span::Id, _: &tracing::span::Id) {}
    fn event(&self, event: &tracing::Event<'_>) {
        if *event.metadata().level() == tracing::Level::ERROR {
            self.errors
                .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
    fn enter(&self, _: &tracing::span::Id) {}
    fn exit(&self, _: &tracing::span::Id) {}
}

/// The web polls the return from the GitHub link page while it is open;
/// every "not linked yet" used to log ERROR. It is an answer (`None`), and
/// logs none.
#[tokio::test]
async fn returning_before_the_link_is_made_is_pending_without_an_error() {
    let fixture = linked(LinkToken::NotLinked, Vec::new());
    let counter = Arc::new(ErrorCounter::default());
    let _default = tracing::subscriber::set_default(Arc::clone(&counter));

    let returned = fixture.returned().await;

    assert!(matches!(returned, Ok(None)), "{returned:?}");
    assert_eq!(counter.errors.load(std::sync::atomic::Ordering::Relaxed), 0);
}

/// Coming back from the link page answers the new link (nothing before it
/// is made); a redirect for a flow this source never started is not its own.
#[tokio::test]
async fn returning_reads_the_new_link() {
    let fixture = linked(LinkToken::NotLinked, Vec::new());
    assert_eq!(fixture.returned().await.unwrap(), None);

    *fixture.link.state.lock().unwrap() = LinkToken::Working {
        link_id: LINK,
        token: "token".to_owned(),
    };
    assert_eq!(
        fixture.returned().await.unwrap(),
        Some(Finished {
            user: user(),
            key: github(),
        })
    );

    let redirect = integrations_core::models::ConnectRedirect {
        state: "state".to_owned(),
        code: Some("code".to_owned()),
        iss: None,
        error: None,
    };
    let answer = fixture
        .source
        .finish(Finish::Redirect {
            redirect: &redirect,
            may_finish: None,
        })
        .await
        .unwrap();
    assert_eq!(answer, None);
}

/// Toggling writes the row at GitHub's address, never with a token in it.
#[tokio::test]
async fn toggling_and_renaming_keep_the_row_without_a_token() {
    let fixture = linked(
        LinkToken::Working {
            link_id: LINK,
            token: "token".to_owned(),
        },
        Vec::new(),
    );

    fixture.set_enabled(&github(), false).await.unwrap();
    fixture.rename(&github(), "Work GitHub").await.unwrap();

    let rows = fixture.store.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].url, GITHUB_MCP_SERVER_URL);
    assert_eq!(rows[0].server_name, "Work GitHub");
    assert!(!rows[0].enabled);
    assert!(rows[0].credentials.is_none());
    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);
    assert!(!connection.enabled);
}

#[tokio::test]
async fn toggling_without_a_link_is_not_found() {
    let fixture = linked(LinkToken::NotLinked, Vec::new());

    let error = fixture.set_enabled(&github(), false).await.unwrap_err();

    assert_eq!(refusal(&error), Some(&SourceRefusal::NotFound(github())));
    assert!(fixture.store.rows().is_empty());
}

#[tokio::test]
async fn only_github_is_served() {
    let fixture = linked(
        LinkToken::Working {
            link_id: LINK,
            token: "token".to_owned(),
        },
        Vec::new(),
    );
    let linear = ConnectorKey::App(ConnectorId::parse("linear").unwrap());
    let server = ConnectorKey::Server(ServerUrl::parse(GITHUB_MCP_SERVER_URL).unwrap());

    for key in [linear, server] {
        for error in [
            fixture
                .connect(&key, ConnectingFor::Themselves)
                .await
                .unwrap_err(),
            fixture.set_enabled(&key, false).await.unwrap_err(),
            fixture.remove(&key).await.unwrap_err(),
        ] {
            assert_eq!(
                refusal(&error),
                Some(&SourceRefusal::Unsupported(key.clone()))
            );
        }
    }
    assert!(fixture.link.unlinked.lock().unwrap().is_empty());
}

/// Removing GitHub unlinks the account and forgets the toggle (rule 8).
#[tokio::test]
async fn removing_github_unlinks_the_account() {
    let fixture = linked(
        LinkToken::Working {
            link_id: LINK,
            token: "token".to_owned(),
        },
        vec![McpServerRecord {
            credentials: Some(StoredCredentials::new(
                "client".to_owned(),
                None,
                Vec::new(),
                None,
            )),
            ..toggle_row(GITHUB_MCP_SERVER_URL, "GitHub", false)
        }],
    );

    let removal = fixture.remove(&github()).await.unwrap();
    assert_eq!(removal.revocation, None);

    assert_eq!(*fixture.link.unlinked.lock().unwrap(), [LINK]);
    assert!(fixture.store.rows().is_empty());
    assert!(
        fixture
            .source
            .connections(&user())
            .await
            .unwrap()
            .is_empty()
    );
}

/// A link GitHub refuses is removed by its id too, and nothing is unlinked
/// for a user who holds no link.
#[tokio::test]
async fn removing_unlinks_only_the_link_read() {
    let refused = linked(LinkToken::NeedsReauth { link_id: LINK }, Vec::new());
    refused.remove(&github()).await.unwrap();
    assert_eq!(*refused.link.unlinked.lock().unwrap(), [LINK]);

    let unlinked = linked(LinkToken::NotLinked, Vec::new());
    unlinked.remove(&github()).await.unwrap();
    assert!(unlinked.link.unlinked.lock().unwrap().is_empty());
}

fn vendor_row(address: &str, credentials: Option<StoredCredentials>) -> McpServerRecord {
    McpServerRecord {
        credentials,
        ..toggle_row(address, "Linear", true)
    }
}

fn redirect(state: &str) -> ConnectRedirect {
    ConnectRedirect {
        state: state.to_owned(),
        code: Some("code".to_owned()),
        iss: None,
        error: None,
    }
}

/// Its catalog is GitHub and every built-in vendor server's app, once each,
/// MCP only, with the shipped display data (or the slug in words), and an
/// icon on every app: the shipped vendor icon, else a monogram.
#[tokio::test]
async fn its_catalog_is_github_and_the_built_in_servers() {
    let fixture = with(
        LinkToken::NotLinked,
        Vec::new(),
        built_in(),
        FakeOAuth::default(),
    );

    let apps = fixture.source.apps().await.unwrap();

    let ids: Vec<&str> = apps.iter().map(|app| app.id.as_str()).collect();
    assert_eq!(ids, ["github", "linear", "linear_projects"]);
    assert!(
        apps.iter()
            .all(|app| app.endpoints == [EndpointName::mcp()].into())
    );
    assert_eq!(apps[1].name.as_deref(), Some("Linear"));
    assert_eq!(apps[1].description.as_deref(), Some("Issue tracking."));
    assert_eq!(apps[1].categories, ["Productivity"]);
    assert_eq!(apps[2].name.as_deref(), Some("Linear Projects"));
    assert_eq!(apps[1].icon.as_str(), "https://linear.app/icon.png");
    assert_eq!(
        apps[2].icon,
        integrations_outbound::icons::monogram("Linear Projects")
    );
    assert_eq!(
        apps[0].icon,
        integrations_outbound::icons::monogram("GitHub")
    );
}

/// A row at a built-in address, in any spelling, is that server's apps
/// here; a row anywhere else is a server added by URL, the custom
/// source's, and never listed here.
#[tokio::test]
async fn a_row_at_a_built_in_address_is_its_apps() {
    let fixture = with(
        LinkToken::NotLinked,
        vec![
            vendor_row(&format!("{LINEAR}/"), Some(granted("token"))),
            vendor_row(WIKI, Some(granted("token"))),
        ],
        built_in(),
        FakeOAuth::default(),
    );

    let connections = fixture.source.connections(&user()).await.unwrap();

    assert_eq!(connections.len(), 1);
    let connection = &connections[0];
    assert_eq!(connection.key, server(LINEAR));
    assert_eq!(
        connection.apps,
        [source_app("linear"), source_app("linear_projects")]
    );
    assert_eq!(
        connection.id,
        ConnectionRef::of_user_server(&user(), LINEAR)
    );
    assert_eq!(connection.grant, GrantState::Working);
    assert!(connection.mcp.is_some() && connection.api.is_none());
}

/// The link and a vendor row are listed side by side.
#[tokio::test]
async fn the_link_and_vendor_rows_are_listed_together() {
    let fixture = with(
        LinkToken::Working {
            link_id: LINK,
            token: "token".to_owned(),
        },
        vec![vendor_row(LINEAR, None)],
        built_in(),
        FakeOAuth::default(),
    );

    let keys: Vec<_> = fixture
        .source
        .connections(&user())
        .await
        .unwrap()
        .into_iter()
        .map(|connection| (connection.key, connection.grant))
        .collect();
    assert_eq!(
        keys,
        [
            (github(), GrantState::Working),
            (server(LINEAR), GrantState::Missing)
        ]
    );
}

/// Connecting a vendor app, or its address, signs in to its server, for a
/// managed account too; an app or address outside the directory is not
/// this source's.
#[tokio::test]
async fn connecting_a_vendor_app_signs_in_to_its_server() {
    let fixture = with(
        LinkToken::NotLinked,
        Vec::new(),
        built_in(),
        FakeOAuth::default(),
    );

    for (target, connecting) in [
        (
            ConnectorKey::App(ConnectorId::parse("linear_projects").unwrap()),
            ConnectingFor::ManagedAccount,
        ),
        (server(LINEAR), ConnectingFor::Themselves),
    ] {
        let step = fixture.connect(&target, connecting).await.unwrap();
        assert_eq!(step, ConnectStep::OpenUrl(Url::parse(AUTHORIZE).unwrap()));
    }
    let started = fixture.oauth.started.lock().unwrap().clone();
    assert_eq!(
        started,
        [
            (LINEAR.to_owned(), "mcp.linear.app".to_owned()),
            (LINEAR.to_owned(), "mcp.linear.app".to_owned())
        ]
    );

    for key in [
        ConnectorKey::App(ConnectorId::parse("notion").unwrap()),
        server(WIKI),
    ] {
        let error = fixture
            .connect(&key, ConnectingFor::Themselves)
            .await
            .unwrap_err();
        assert_eq!(refusal(&error), Some(&SourceRefusal::Unsupported(key)));
    }
    assert_eq!(fixture.oauth.started.lock().unwrap().len(), 2);
}

/// A redirect for a sign-in to a built-in address is redeemed when the
/// caller may finish it, and answers the user and the server's address.
#[tokio::test]
async fn a_vendor_sign_in_redirect_is_redeemed() {
    let fixture = with(
        LinkToken::NotLinked,
        Vec::new(),
        built_in(),
        FakeOAuth::pending_for("mine", user(), LINEAR),
    );

    let finished = fixture
        .source
        .finish(Finish::Redirect {
            redirect: &redirect("mine"),
            may_finish: Some(&[user()]),
        })
        .await
        .unwrap();

    assert_eq!(
        finished,
        Some(Finished {
            user: user(),
            key: server(LINEAR),
        })
    );
    assert_eq!(*fixture.oauth.redeemed.lock().unwrap(), ["mine"]);
}

/// A flow to a server added by URL is the custom source's, and a flow for
/// an account the caller may not finish it for is not the caller's: both
/// are answered `None` and left pending.
#[tokio::test]
async fn a_redirect_that_is_not_its_own_is_left_untouched() {
    let other = MacroUserIdStr::parse_from_str("macro|other@example.com")
        .unwrap()
        .into_owned();
    let custom = with(
        LinkToken::NotLinked,
        Vec::new(),
        built_in(),
        FakeOAuth::pending_for("custom", user(), WIKI),
    );
    let answer = custom
        .source
        .finish(Finish::Redirect {
            redirect: &redirect("custom"),
            may_finish: None,
        })
        .await
        .unwrap();
    assert_eq!(answer, None);
    assert!(custom.oauth.redeemed.lock().unwrap().is_empty());

    let theirs = with(
        LinkToken::NotLinked,
        Vec::new(),
        built_in(),
        FakeOAuth::pending_for("theirs", other.clone(), LINEAR),
    );
    let refused = theirs
        .source
        .finish(Finish::Redirect {
            redirect: &redirect("theirs"),
            may_finish: Some(&[user()]),
        })
        .await
        .unwrap();
    assert_eq!(refused, None);
    assert!(theirs.oauth.redeemed.lock().unwrap().is_empty());

    let public = theirs
        .source
        .finish(Finish::Redirect {
            redirect: &redirect("theirs"),
            may_finish: None,
        })
        .await
        .unwrap();
    assert_eq!(public.map(|finished| finished.user), Some(other));
}

/// Coming back from a vendor sign-in answers the row its redirect stored,
/// once that holds a grant; before, or for an app outside the directory,
/// nothing.
#[tokio::test]
async fn returning_from_a_vendor_sign_in_answers_the_stored_row() {
    async fn returned(fixture: &Fixture, app: &str) -> Option<Finished> {
        fixture
            .source
            .finish(Finish::Returned {
                user: &user(),
                app: &source_app(app),
            })
            .await
            .unwrap()
    }

    let unsigned = with(
        LinkToken::NotLinked,
        vec![vendor_row(LINEAR, None)],
        built_in(),
        FakeOAuth::default(),
    );
    assert_eq!(returned(&unsigned, "linear").await, None);

    let signed = with(
        LinkToken::NotLinked,
        vec![vendor_row(LINEAR, Some(granted("token")))],
        built_in(),
        FakeOAuth::default(),
    );
    assert_eq!(
        returned(&signed, "linear_projects").await,
        Some(Finished {
            user: user(),
            key: server(LINEAR),
        })
    );
    assert_eq!(returned(&signed, "notion").await, None);
}

/// Toggling, renaming and removing a vendor row change that row, in the
/// spelling it was stored under; a row at a server added by URL is not
/// this source's to change.
#[tokio::test]
async fn a_vendor_row_is_changed_and_removed_here() {
    let stored = format!("{LINEAR}/");
    let fixture = with(
        LinkToken::NotLinked,
        vec![
            vendor_row(&stored, Some(granted("token"))),
            vendor_row(WIKI, None),
        ],
        built_in(),
        FakeOAuth::default(),
    );

    fixture.set_enabled(&server(LINEAR), false).await.unwrap();
    fixture
        .rename(&server(LINEAR), "Work Linear")
        .await
        .unwrap();
    let row = fixture
        .store
        .rows()
        .into_iter()
        .find(|row| row.url == stored)
        .unwrap();
    assert!(!row.enabled);
    assert_eq!(row.server_name, "Work Linear");
    assert!(row.credentials.is_some());

    let error = fixture.set_enabled(&server(WIKI), false).await.unwrap_err();
    assert_eq!(
        refusal(&error),
        Some(&SourceRefusal::Unsupported(server(WIKI)))
    );

    let removal = fixture.remove(&server(LINEAR)).await.unwrap();
    assert_eq!(removal.revocation, None);
    let urls: Vec<_> = fixture
        .store
        .rows()
        .into_iter()
        .map(|row| row.url)
        .collect();
    assert_eq!(urls, [WIKI]);
    assert!(fixture.link.unlinked.lock().unwrap().is_empty());
}

/// The proxy stamps a vendor row's grant onto calls to its server.
#[tokio::test]
async fn the_proxy_gets_a_vendor_rows_bearer() {
    let fixture = with(
        LinkToken::NotLinked,
        vec![vendor_row(LINEAR, Some(granted("vendor-token")))],
        built_in(),
        FakeOAuth::default(),
    );
    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);

    let upstream = connection.mcp.unwrap().upstream().await.unwrap();

    assert_eq!(upstream.url().as_str(), LINEAR);
    assert_eq!(upstream.bearer(), Some("vendor-token"));
}
