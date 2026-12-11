use super::*;
use integrations_core::models::{ConnectRedirect, ConnectingFor, Upstream};
use integrations_core::ports::GrantState;
use integrations_core::served::ConnectionRef;
use integrations_core::source::ServerDirectory as _;
use integrations_outbound::guarded_http::AddressPolicy;
use integrations_outbound::mcp_servers::fake_oauth::{AUTHORIZE, FakeOAuth, granted};
use integrations_outbound::mcp_servers::memory_store::MemoryStore;
use integrations_outbound::mcp_servers::models::MacroUserIdStr;
use integrations_outbound::mcp_servers::models::{GITHUB_MCP_SERVER_URL, StoredCredentials};
use integrations_outbound::overlays::FakeOverlays;
use macro_user_id::cowlike::CowLike;
use oauth2::basic::BasicTokenType;
use oauth2::{AccessToken, RefreshToken, StandardTokenResponse};
use rmcp::transport::auth::VendorExtraTokenFields;
use std::sync::Mutex;
use url::Url;

const WIKI: &str = "https://wiki.example.com/mcp";
/// An address in the built-in directory, which the native source owns.
const LINEAR: &str = "https://mcp.linear.app/mcp";

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|owner@example.com")
        .unwrap()
        .into_owned()
}

fn row(url: &str, enabled: bool) -> McpServerRecord {
    McpServerRecord {
        icon_url: None,
        user_id: user(),
        url: url.to_owned(),
        server_name: "Wiki".to_owned(),
        credentials: None,
        static_auth: None,
        enabled,
    }
}

/// A grant whose access token expired an hour ago, with `refresh` to
/// refresh it, if any.
fn expired(refresh: Option<&str>) -> StoredCredentials {
    let mut token = StandardTokenResponse::new(
        AccessToken::new("old".to_owned()),
        BasicTokenType::Bearer,
        VendorExtraTokenFields::default(),
    );
    token.set_expires_in(Some(&std::time::Duration::from_secs(60)));
    token.set_refresh_token(refresh.map(|refresh| RefreshToken::new(refresh.to_owned())));
    let received_at = integrations_outbound::mcp_servers::server_access::now_epoch_secs() - 3600;
    StoredCredentials::new(
        "client".to_owned(),
        Some(token),
        Vec::new(),
        Some(received_at),
    )
}

/// A client registered for a sign-in that never finished.
fn unfinished() -> StoredCredentials {
    StoredCredentials::new("client".to_owned(), None, Vec::new(), None)
}

fn server(url: &str) -> ConnectorKey {
    ConnectorKey::Server(ServerUrl::parse(url).unwrap())
}

fn url(url: &str) -> ServerUrl {
    ServerUrl::parse(url).unwrap()
}

fn source_app(id: &str) -> SourceAppId {
    SourceAppId::parse(id).unwrap()
}

fn overlays(entries: &[(&str, &str)]) -> Overlays {
    Overlays::new(
        entries
            .iter()
            .map(|(slug, server)| (ConnectorId::parse(slug).unwrap(), url(server))),
    )
}

fn refusal(error: &Report) -> Option<&SourceRefusal> {
    error.downcast_current_context::<SourceRefusal>()
}

struct Fixture {
    store: Arc<MemoryStore>,
    oauth: Arc<FakeOAuth>,
    source: CustomSource<MemoryStore, FakeOAuth>,
}

fn holding(rows: Vec<McpServerRecord>) -> Fixture {
    with(rows, Overlays::default(), FakeOAuth::default())
}

/// The built-in directory holding Linear.
fn built_in() -> Overlays {
    overlays(&[("linear", LINEAR)])
}

fn with(rows: Vec<McpServerRecord>, overlays: Overlays, oauth: FakeOAuth) -> Fixture {
    let store = Arc::new(MemoryStore::holding(rows));
    let oauth = Arc::new(oauth);
    let source = CustomSource::new(
        store.clone(),
        oauth.clone(),
        McpHttp::new(AddressPolicy::AnyAddress).unwrap(),
        Arc::new(FakeOverlays(overlays)),
    );
    Fixture {
        store,
        oauth,
        source,
    }
}

impl Fixture {
    async fn connect(&self, target: ConnectTarget<'_>) -> Result<ConnectStep, Report> {
        self.source
            .connect(ConnectRequest {
                user: &user(),
                target,
                connecting: ConnectingFor::Themselves,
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
            .remove(&user(), key, RemoveMode::BestEffort)
            .await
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

#[test]
fn it_declares_itself_custom_and_first_party() {
    let info = holding(Vec::new()).source.info();
    assert_eq!(info.id.as_str(), "custom");
    assert_eq!(info.provider.key, "custom");
    assert_eq!(info.provider.name, "Custom");
    assert!(!info.provider.third_party);
    assert_eq!(info.api, ApiTraits::default());
}

/// It has no catalog: the built-in vendor servers are the native source's,
/// and a server added by URL is to no app.
#[tokio::test]
async fn it_has_no_catalog() {
    let fixture = with(Vec::new(), built_in(), FakeOAuth::default());

    assert!(fixture.source.apps().await.unwrap().is_empty());
}

/// A row at a built-in address is the native source's and never listed
/// here, in any spelling; every other row is a server, to no app.
#[tokio::test]
async fn a_row_at_a_built_in_address_is_never_listed_here() {
    let fixture = with(
        vec![
            row(&format!("{LINEAR}/"), true),
            row("https://other.example.com/mcp", true),
        ],
        built_in(),
        FakeOAuth::default(),
    );

    let connections = fixture.source.connections(&user()).await.unwrap();

    assert_eq!(connections.len(), 1);
    assert_eq!(connections[0].key, server("https://other.example.com/mcp"));
    assert!(connections[0].apps.is_empty());
}

/// Every row is reported as its server's address, normalized; the resolver
/// decides which addresses are apps.
#[tokio::test]
async fn every_row_is_its_servers_address() {
    let fixture = holding(vec![
        McpServerRecord {
            credentials: Some(granted("token")),
            ..row("https://mcp.linear.app/mcp/", true)
        },
        row(WIKI, false),
    ]);

    let connections = fixture.source.connections(&user()).await.unwrap();

    let keys: Vec<_> = connections.iter().map(|c| c.key.clone()).collect();
    assert_eq!(keys, [server("https://mcp.linear.app/mcp"), server(WIKI)]);
    assert_eq!(
        connections[0].id,
        ConnectionRef::of_user_server(&user(), "https://mcp.linear.app/mcp")
    );
    assert!(
        connections
            .iter()
            .all(|c| c.mcp.is_some() && c.api.is_none())
    );
    assert!(connections[0].enabled);
    assert!(!connections[1].enabled);
}

/// A row's grant, from what the row shows: a finished grant works, a
/// sign-in that never finished or an expired token with nothing to refresh
/// it is dead, and a row never signed in to holds none.
#[tokio::test]
async fn a_rows_grant_is_read_from_the_row() {
    let fixture = holding(vec![
        McpServerRecord {
            credentials: Some(granted("token")),
            ..row("https://a.example.com/mcp", true)
        },
        McpServerRecord {
            credentials: Some(unfinished()),
            ..row("https://b.example.com/mcp", true)
        },
        row("https://c.example.com/mcp", true),
        McpServerRecord {
            credentials: Some(expired(None)),
            ..row("https://d.example.com/mcp", true)
        },
        McpServerRecord {
            credentials: Some(expired(Some("refresh"))),
            ..row("https://e.example.com/mcp", true)
        },
    ]);

    let grants: Vec<_> = fixture
        .source
        .connections(&user())
        .await
        .unwrap()
        .iter()
        .map(|c| c.grant)
        .collect();
    assert_eq!(
        grants,
        [
            GrantState::Working,
            GrantState::Dead,
            GrantState::Missing,
            GrantState::Dead,
            GrantState::Working
        ]
    );
}

/// GitHub's row belongs to the account link source, in any spelling.
#[tokio::test]
async fn githubs_address_is_left_to_the_link() {
    let fixture = holding(vec![
        McpServerRecord {
            credentials: Some(granted("token")),
            ..row(&format!("{GITHUB_MCP_SERVER_URL}/"), true)
        },
        row(WIKI, true),
    ]);

    let keys: Vec<_> = fixture
        .source
        .connections(&user())
        .await
        .unwrap()
        .into_iter()
        .map(|c| c.key)
        .collect();
    assert_eq!(keys, [server(WIKI)]);

    let github = url(GITHUB_MCP_SERVER_URL);
    let error = fixture
        .connect(ConnectTarget::Server(&github))
        .await
        .unwrap_err();
    assert!(matches!(
        refusal(&error),
        Some(SourceRefusal::Unsupported(_))
    ));
}

#[tokio::test]
async fn another_users_rows_are_not_listed() {
    let other = MacroUserIdStr::parse_from_str("macro|other@example.com")
        .unwrap()
        .into_owned();
    let fixture = holding(vec![McpServerRecord {
        user_id: other,
        ..row(WIKI, true)
    }]);

    assert!(
        fixture
            .source
            .connections(&user())
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn a_user_adds_a_server_enabled_and_not_signed_in() {
    let fixture = holding(Vec::new());
    let url = ServerUrl::parse("http://localhost:9000/mcp").unwrap();

    let added = fixture
        .source
        .add_server(&user(), &url, " Local ", AddedBy::User, None)
        .await
        .unwrap();

    assert_eq!(added.key, ConnectorKey::Server(url));
    assert_eq!(added.name, "Local");
    assert!(added.enabled);
    assert_eq!(added.grant, GrantState::Missing);
    assert_eq!(fixture.store.rows().len(), 1);
}

/// Adding a URL the user already has, in another spelling, returns the
/// stored row with its grant untouched.
#[tokio::test]
async fn adding_a_held_url_keeps_its_grant() {
    let fixture = holding(vec![McpServerRecord {
        credentials: Some(granted("token")),
        ..row(&format!("{WIKI}/"), false)
    }]);

    let added = fixture
        .source
        .add_server(
            &user(),
            &ServerUrl::parse(WIKI).unwrap(),
            "Other",
            AddedBy::User,
            None,
        )
        .await
        .unwrap();

    assert_eq!(added.grant, GrantState::Working);
    assert!(!added.enabled);
    assert_eq!(added.name, "Wiki");
    let rows = fixture.store.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].url, format!("{WIKI}/"));
}

/// Macro connects to what an agent adds, so an agent may only add public
/// `https` servers.
#[tokio::test]
async fn an_agent_may_only_add_public_https() {
    let fixture = holding(Vec::new());

    for url in [
        "http://wiki.example.com/mcp",
        "https://localhost/mcp",
        "https://10.0.0.5/mcp",
        "https://db.internal/mcp",
    ] {
        let url = ServerUrl::parse(url).unwrap();
        let error = fixture
            .source
            .add_server(&user(), &url, "Wiki", AddedBy::Agent, None)
            .await
            .unwrap_err();
        assert_eq!(refusal(&error), Some(&SourceRefusal::NonPublic(url)));
    }
    assert!(fixture.store.rows().is_empty());

    fixture
        .source
        .add_server(
            &user(),
            &ServerUrl::parse(WIKI).unwrap(),
            "Wiki",
            AddedBy::Agent,
            None,
        )
        .await
        .unwrap();
    assert_eq!(fixture.store.rows().len(), 1);
}

#[tokio::test]
async fn an_empty_name_is_refused() {
    let fixture = holding(vec![row(WIKI, true)]);

    let error = fixture
        .source
        .add_server(
            &user(),
            &ServerUrl::parse("https://new.example.com/mcp").unwrap(),
            "  ",
            AddedBy::User,
            None,
        )
        .await
        .unwrap_err();
    assert_eq!(refusal(&error), Some(&SourceRefusal::EmptyName));

    let error = fixture.rename(&server(WIKI), " ").await.unwrap_err();
    assert_eq!(refusal(&error), Some(&SourceRefusal::EmptyName));
}

/// Changes find the row by its normalized address and save it in the
/// spelling it was stored under, keeping its grant.
#[tokio::test]
async fn toggling_and_renaming_change_the_stored_row() {
    let stored = format!("{WIKI}/");
    let fixture = holding(vec![McpServerRecord {
        credentials: Some(granted("token")),
        ..row(&stored, true)
    }]);

    fixture.set_enabled(&server(WIKI), false).await.unwrap();
    fixture.rename(&server(WIKI), "Team wiki").await.unwrap();

    let rows = fixture.store.rows();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].url, stored);
    assert!(!rows[0].enabled);
    assert_eq!(rows[0].server_name, "Team wiki");
    assert!(rows[0].credentials.is_some());
}

#[tokio::test]
async fn changing_a_server_the_user_lacks_is_not_found() {
    let fixture = holding(Vec::new());

    let error = fixture.set_enabled(&server(WIKI), false).await.unwrap_err();
    assert_eq!(
        refusal(&error),
        Some(&SourceRefusal::NotFound(server(WIKI)))
    );
}

#[tokio::test]
async fn removing_deletes_the_row_in_its_stored_spelling() {
    let fixture = holding(vec![row(&format!("{WIKI}/"), true)]);

    let removal = fixture.remove(&server(WIKI)).await.unwrap();
    assert_eq!(removal.revocation, None);
    assert!(fixture.store.rows().is_empty());

    // Removing again succeeds.
    fixture.remove(&server(WIKI)).await.unwrap();
}

/// Signing in starts the OAuth flow for the stored row, or for an address
/// not added yet under its host's name.
#[tokio::test]
async fn connecting_a_server_starts_its_oauth_sign_in() {
    let fixture = holding(vec![row(&format!("{WIKI}/"), true)]);

    let step = fixture
        .connect(ConnectTarget::Server(&url(WIKI)))
        .await
        .unwrap();
    assert_eq!(step, ConnectStep::OpenUrl(Url::parse(AUTHORIZE).unwrap()));

    fixture
        .connect(ConnectTarget::Server(&url("https://new.example.com/mcp")))
        .await
        .unwrap();

    assert_eq!(
        *fixture.oauth.started.lock().unwrap(),
        [
            (format!("{WIKI}/"), "Wiki".to_owned()),
            (
                "https://new.example.com/mcp".to_owned(),
                "new.example.com".to_owned()
            ),
        ]
    );
}

async fn upstream(record: McpServerRecord) -> Result<Upstream, Report> {
    let fixture = holding(vec![record]);
    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);
    connection.mcp.unwrap().upstream().await
}

/// A live token goes to the proxy as the bearer, without touching the
/// network.
#[tokio::test]
async fn the_proxy_gets_the_live_bearer() {
    let upstream = upstream(McpServerRecord {
        credentials: Some(granted("live")),
        ..row(WIKI, true)
    })
    .await
    .unwrap();

    assert_eq!(upstream.url().as_str(), WIKI);
    assert_eq!(upstream.bearer(), Some("live"));
    // A server added by URL is served by its host, and the row is known by
    // a hash of its owner and address.
    let by = upstream.served_by();
    assert_eq!(by.source, ID);
    assert_eq!(by.app.as_str(), "wiki.example.com");
    assert_eq!(by.connection, ConnectionRef::of_user_server(&user(), WIKI));
    assert!(!by.connection.as_str().contains("example"));
}

/// A server added without signing in is called anonymously.
#[tokio::test]
async fn a_server_without_a_grant_is_called_anonymously() {
    let upstream = upstream(row(WIKI, true)).await.unwrap();

    assert_eq!(upstream.bearer(), None);
}

#[tokio::test]
async fn a_sign_in_that_never_finished_needs_reauth() {
    let error = upstream(McpServerRecord {
        credentials: Some(unfinished()),
        ..row(WIKI, true)
    })
    .await
    .unwrap_err();

    assert_eq!(
        refusal(&error),
        Some(&SourceRefusal::NeedsReauth(server(WIKI)))
    );
}

/// A server needs no browser session of the account it is for, so an owner
/// may connect one for an account they manage.
#[tokio::test]
async fn a_managed_account_may_be_connected() {
    let fixture = holding(Vec::new());
    let wiki = url(WIKI);

    fixture
        .source
        .connect(ConnectRequest {
            user: &user(),
            target: ConnectTarget::Server(&wiki),
            connecting: ConnectingFor::ManagedAccount,
        })
        .await
        .unwrap();
}

/// No app is connected here, a built-in one included: those are the
/// native source's.
#[tokio::test]
async fn no_app_is_connected_here() {
    let fixture = with(Vec::new(), built_in(), FakeOAuth::default());

    for slug in ["linear", "wiki"] {
        let error = fixture
            .connect(ConnectTarget::App(&source_app(slug)))
            .await
            .unwrap_err();
        assert_eq!(
            refusal(&error),
            Some(&SourceRefusal::Unsupported(ConnectorKey::App(
                ConnectorId::parse(slug).unwrap()
            )))
        );
    }
    assert!(fixture.oauth.started.lock().unwrap().is_empty());
}

/// A built-in address typed in by URL is still signed in to from here; its
/// redirect is the native source's to redeem.
#[tokio::test]
async fn a_built_in_address_may_be_signed_in_to_by_url() {
    let fixture = with(Vec::new(), built_in(), FakeOAuth::default());

    fixture
        .connect(ConnectTarget::Server(&url(LINEAR)))
        .await
        .unwrap();

    assert_eq!(
        fixture.oauth.started.lock().unwrap()[0].0,
        LINEAR.to_owned()
    );
}

/// A row at a built-in address is never changed or deleted from here.
#[tokio::test]
async fn a_built_in_address_is_not_changed_here() {
    let fixture = with(vec![row(LINEAR, true)], built_in(), FakeOAuth::default());

    let error = fixture
        .set_enabled(&server(LINEAR), false)
        .await
        .unwrap_err();
    assert_eq!(
        refusal(&error),
        Some(&SourceRefusal::NotFound(server(LINEAR)))
    );
    fixture.remove(&server(LINEAR)).await.unwrap();

    let rows = fixture.store.rows();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].enabled);
}

/// A redirect for a sign-in this source started is redeemed, and answers
/// the user it was for and the server's address.
#[tokio::test]
async fn a_sign_in_redirect_is_redeemed() {
    let fixture = with(
        Vec::new(),
        Overlays::default(),
        FakeOAuth::pending_for("mine", user(), WIKI),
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
            key: server(WIKI),
        })
    );
    assert_eq!(*fixture.oauth.redeemed.lock().unwrap(), ["mine"]);
}

/// Another source's flow, or one for an account the caller may not finish
/// it for, is answered `None` and left pending; the public callback (no
/// caller) redeems any of this source's flows.
#[tokio::test]
async fn a_redirect_that_is_not_the_callers_is_left_untouched() {
    let other = MacroUserIdStr::parse_from_str("macro|other@example.com")
        .unwrap()
        .into_owned();
    let fixture = with(
        Vec::new(),
        Overlays::default(),
        FakeOAuth::pending_for("theirs", other.clone(), WIKI),
    );

    let unknown = fixture
        .source
        .finish(Finish::Redirect {
            redirect: &redirect("someone-elses"),
            may_finish: None,
        })
        .await
        .unwrap();
    assert_eq!(unknown, None);

    let refused = fixture
        .source
        .finish(Finish::Redirect {
            redirect: &redirect("theirs"),
            may_finish: Some(&[user()]),
        })
        .await
        .unwrap();
    assert_eq!(refused, None);
    assert!(fixture.oauth.redeemed.lock().unwrap().is_empty());

    let public = fixture
        .source
        .finish(Finish::Redirect {
            redirect: &redirect("theirs"),
            may_finish: None,
        })
        .await
        .unwrap();
    assert_eq!(public.map(|finished| finished.user), Some(other));
}

/// An authorization server's refusal is the connect refused, with nothing
/// redeemed.
#[tokio::test]
async fn a_refused_sign_in_is_refused_connect() {
    let fixture = with(
        Vec::new(),
        Overlays::default(),
        FakeOAuth::pending_for("mine", user(), WIKI),
    );
    let denied = ConnectRedirect {
        code: None,
        error: Some("access_denied".to_owned()),
        ..redirect("mine")
    };

    let error = fixture
        .source
        .finish(Finish::Redirect {
            redirect: &denied,
            may_finish: None,
        })
        .await
        .unwrap_err();

    assert_eq!(
        refusal(&error),
        Some(&SourceRefusal::RefusedConnect("access_denied".to_owned()))
    );
    assert!(fixture.oauth.redeemed.lock().unwrap().is_empty());
}

/// A sign-in redirect to a built-in address is the native source's: it is
/// answered `None` and left pending.
#[tokio::test]
async fn a_redirect_to_a_built_in_address_is_left_for_native() {
    let fixture = with(
        Vec::new(),
        built_in(),
        FakeOAuth::pending_for("linear", user(), LINEAR),
    );

    let answer = fixture
        .source
        .finish(Finish::Redirect {
            redirect: &redirect("linear"),
            may_finish: None,
        })
        .await
        .unwrap();

    assert_eq!(answer, None);
    assert!(fixture.oauth.redeemed.lock().unwrap().is_empty());
}

/// Nothing comes back to an app here: returning from a sign-in is answered
/// `None`, even for a row it holds a grant for.
#[tokio::test]
async fn returning_from_a_sign_in_is_never_answered_here() {
    let fixture = with(
        vec![McpServerRecord {
            credentials: Some(granted("token")),
            ..row(LINEAR, true)
        }],
        built_in(),
        FakeOAuth::default(),
    );

    let answer = fixture
        .source
        .finish(Finish::Returned {
            user: &user(),
            app: &source_app("linear"),
        })
        .await
        .unwrap();
    assert_eq!(answer, None);
}

/// Adding a server at a built-in address stores the row and answers it as
/// that app's; from then on the native source lists it, never this one.
#[tokio::test]
async fn a_server_added_at_a_built_in_address_is_that_apps_row() {
    let fixture = with(Vec::new(), built_in(), FakeOAuth::default());

    let added = fixture
        .source
        .add_server(&user(), &url(LINEAR), "Linear", AddedBy::User, None)
        .await
        .unwrap();

    assert_eq!(added.key, server(LINEAR));
    assert_eq!(added.apps, [source_app("linear")]);
    assert_eq!(fixture.store.rows().len(), 1);
    assert!(
        fixture
            .source
            .connections(&user())
            .await
            .unwrap()
            .is_empty()
    );
}

/// An MCP server that lists tools for one bearer and answers 401 to any
/// other, with the bearers it was sent.
async fn mcp_server(accepted: &'static str) -> (String, Arc<Mutex<Vec<String>>>) {
    use rmcp::model::{ServerCapabilities, ServerConfig};
    use rmcp::transport::streamable_http_server::{
        StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
    };

    #[derive(Clone)]
    struct Tools;
    impl rmcp::ServerHandler for Tools {
        fn get_info(&self) -> ServerConfig {
            ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
                .with_server_info(
                    rmcp::model::Implementation::new("wiki", "1.0").with_icons(vec![
                        rmcp::model::Icon::new("http://insecure.example/icon.png"),
                        rmcp::model::Icon::new(SERVER_ICON),
                    ]),
                )
        }
    }

    let bearers = Arc::new(Mutex::new(Vec::new()));
    let seen = bearers.clone();
    let mut config = StreamableHttpServerConfig::default();
    config.json_response = true;
    let app = axum::Router::new()
        .nest_service(
            "/mcp",
            StreamableHttpService::new(
                || Ok(Tools),
                Arc::new(LocalSessionManager::default()),
                config,
            ),
        )
        .layer(axum::middleware::from_fn(
            move |request: axum::extract::Request, next: axum::middleware::Next| {
                let seen = seen.clone();
                async move {
                    let bearer = request
                        .headers()
                        .get(http::header::AUTHORIZATION)
                        .and_then(|value| value.to_str().ok())
                        .unwrap_or_default()
                        .trim_start_matches("Bearer ")
                        .to_owned();
                    seen.lock().unwrap().push(bearer.clone());
                    if bearer != accepted {
                        use axum::response::IntoResponse as _;
                        return http::StatusCode::UNAUTHORIZED.into_response();
                    }
                    next.run(request).await
                }
            },
        ));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://127.0.0.1:{port}/mcp"), bearers)
}

/// The icon the test MCP server names in its `serverInfo`.
const SERVER_ICON: &str = "https://wiki.example.com/icon.png";

/// Dialing opens one unnamed session with the row's grant, served by the
/// custom source and the server's host.
#[tokio::test]
async fn dialing_opens_one_session_with_the_rows_grant() {
    let (address, bearers) = mcp_server("live").await;
    let fixture = holding(vec![McpServerRecord {
        credentials: Some(granted("live")),
        ..row(&address, true)
    }]);
    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);

    let dialed = connection.mcp.unwrap().dial().await.unwrap();

    assert_eq!(dialed.len(), 1);
    assert_eq!(dialed[0].server, None);
    assert_eq!(dialed[0].session.by.source, ID);
    assert_eq!(dialed[0].session.by.app, source_app("127.0.0.1"));
    assert_eq!(dialed[0].session.by.connection, connection.id);
    // Discovery requests go without a bearer; the MCP session with it.
    let sent = bearers.lock().unwrap().clone();
    assert!(
        sent.iter()
            .all(|bearer| bearer.is_empty() || bearer == "live"),
        "{sent:?}"
    );
    assert!(sent.iter().any(|bearer| bearer == "live"), "{sent:?}");
}

/// Every connection has an icon: before Macro first dials a server, its
/// site's favicon (or a monogram for a server with no site).
#[tokio::test]
async fn every_connection_has_an_icon() {
    let fixture = holding(vec![
        row("https://mcp.wiki.example.com/mcp", true),
        McpServerRecord {
            server_name: "Local".to_owned(),
            ..row("http://localhost:3000/mcp", true)
        },
    ]);

    let connections = fixture.source.connections(&user()).await.unwrap();

    let icons: Vec<&str> = connections
        .iter()
        .map(|connection| connection.icon.as_ref().unwrap().as_str())
        .collect();
    assert_eq!(icons[0], "https://example.com/favicon.ico");
    assert_eq!(
        connections[1].icon,
        Some(integrations_outbound::icons::monogram("Local"))
    );
}

/// Dialing records the first showable icon the server names in its
/// `serverInfo`, and the connection shows it from then on.
#[tokio::test]
async fn dialing_records_the_servers_own_icon() {
    let (address, _) = mcp_server("live").await;
    let fixture = holding(vec![McpServerRecord {
        credentials: Some(granted("live")),
        ..row(&address, true)
    }]);
    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);
    assert_eq!(
        connection.icon,
        Some(integrations_outbound::icons::monogram("Wiki"))
    );

    connection.mcp.unwrap().dial().await.unwrap();

    assert_eq!(
        fixture.store.rows()[0].icon_url.as_deref(),
        Some(SERVER_ICON)
    );
    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);
    assert_eq!(connection.icon.unwrap().as_str(), SERVER_ICON);
}

/// A server that refuses the grant fails the dial.
#[tokio::test]
async fn a_refused_grant_fails_the_dial() {
    let (address, bearers) = mcp_server("other").await;
    let fixture = holding(vec![McpServerRecord {
        credentials: Some(granted("stale")),
        ..row(&address, true)
    }]);
    let connection = fixture.source.connections(&user()).await.unwrap().remove(0);

    assert!(connection.mcp.unwrap().dial().await.is_err());
    assert!(
        bearers
            .lock()
            .unwrap()
            .iter()
            .any(|bearer| bearer == "stale")
    );
}

/// Adding a custom server with a static API key connects immediately without
/// OAuth, sends the bearer or custom header in upstream and dial, supports
/// key rotation and clearing, and rejects static keys for built-in overlays.
#[tokio::test]
async fn static_api_key_server_connects_immediately_rotates_and_rejects_overlays() {
    use integrations_core::models::{InvalidServerAuth, ServerAuth, StaticServerAuth};

    // Built-in overlay address refuses static API key auth.
    let overlay_fixture = with(Vec::new(), built_in(), FakeOAuth::default());
    let key = StaticServerAuth::new("sk_1", None).unwrap();
    let overlay_err = overlay_fixture
        .source
        .add_server(&user(), &url(LINEAR), "Linear", AddedBy::User, Some(key))
        .await
        .unwrap_err();
    assert_eq!(
        refusal(&overlay_err),
        Some(&SourceRefusal::InvalidServerAuth(
            InvalidServerAuth::UnsupportedForApp
        ))
    );

    // Custom server with Bearer static key connects immediately.
    let (address, bearers) = mcp_server("sk_bearer_live").await;
    let fixture = holding(Vec::new());
    let bearer_auth = StaticServerAuth::new("Bearer sk_bearer_live", None).unwrap();
    let added = fixture
        .source
        .add_server(
            &user(),
            &url(&address),
            "Keyed Server",
            AddedBy::User,
            Some(bearer_auth),
        )
        .await
        .unwrap();
    assert_eq!(added.grant, GrantState::Working);
    assert_eq!(added.auth, Some(ServerAuth::ApiKey { header_name: None }));
    assert!(added.enabled);

    // Upstream returns bearer token directly.
    let up = added.mcp.as_ref().unwrap().upstream().await.unwrap();
    assert_eq!(up.bearer(), Some("sk_bearer_live"));
    assert!(up.headers().is_empty());

    // Dialing sends the Bearer token without touching OAuth.
    let dialed = added.mcp.as_ref().unwrap().dial().await.unwrap();
    assert_eq!(dialed.len(), 1);
    assert!(
        bearers
            .lock()
            .unwrap()
            .iter()
            .all(|token| token == "sk_bearer_live")
    );

    // Rotating to a custom header updates upstream and metadata.
    let custom_auth = StaticServerAuth::new("sk_rotated", Some("X-API-Key")).unwrap();
    fixture
        .source
        .update(
            &user(),
            &server(&address),
            &ConnectionChange::StaticAuth(Some(custom_auth)),
        )
        .await
        .unwrap();
    let updated = fixture.source.connections(&user()).await.unwrap().remove(0);
    assert_eq!(
        updated.auth,
        Some(ServerAuth::ApiKey {
            header_name: Some("x-api-key".to_owned()),
        })
    );
    let custom_up = updated.mcp.unwrap().upstream().await.unwrap();
    assert_eq!(custom_up.bearer(), None);
    let header_val = custom_up.headers().get("x-api-key").unwrap();
    assert_eq!(header_val.to_str().unwrap(), "sk_rotated");
    assert!(header_val.is_sensitive());

    // Clearing static auth switches back to OAuth metadata.
    fixture
        .source
        .update(
            &user(),
            &server(&address),
            &ConnectionChange::StaticAuth(None),
        )
        .await
        .unwrap();
    let cleared = fixture.source.connections(&user()).await.unwrap().remove(0);
    assert_eq!(cleared.auth, Some(ServerAuth::OAuth));
    assert_eq!(cleared.grant, GrantState::Missing);
}

/// Clicking Sign in on a custom server that returns 401 on OAuth discovery
/// returns `SourceRefusal::OAuthNotSupported` instead of an internal 500.
#[tokio::test]
async fn sign_in_on_server_returning_401_for_oauth_discovery_is_oauth_not_supported() {
    use axum::{Router, http::StatusCode, routing::any};
    use integrations_outbound::mcp_servers::models::OAuthClientMetadata;
    use integrations_outbound::mcp_servers::oauth::OAuthService;
    use integrations_outbound::mcp_servers::store::{OAuthStateStore, PendingAuth};

    #[derive(Default)]
    struct UnusedStateStore;
    impl OAuthStateStore for UnusedStateStore {
        async fn save(&self, _csrf_token: &str, _pending: PendingAuth) -> anyhow::Result<()> {
            unreachable!()
        }
        async fn take(&self, _csrf_token: &str) -> anyhow::Result<Option<PendingAuth>> {
            unreachable!()
        }
        async fn peek(&self, _csrf_token: &str) -> anyhow::Result<Option<PendingAuth>> {
            unreachable!()
        }
    }

    // Server returns bare 401 Unauthorized (no OAuth WWW-Authenticate / metadata).
    let app = Router::new().fallback(any(|| async { StatusCode::UNAUTHORIZED }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });

    let server_url = format!("http://127.0.0.1:{port}/mcp");
    let store = Arc::new(MemoryStore::holding(vec![row(&server_url, true)]));
    let http = McpHttp::new(AddressPolicy::AnyAddress).unwrap();
    let metadata = OAuthClientMetadata::new(
        "https://document-cognition.macro.com/mcp/servers/auth/client-metadata".to_owned(),
        "https://document-cognition.macro.com/mcp/servers/auth/callback".to_owned(),
    );
    let oauth = Arc::new(OAuthService::new(
        MemoryStore::default(),
        UnusedStateStore,
        metadata,
        http.clone(),
        integrations_outbound::mcp_servers::provider_registry::PreRegisteredProviders::empty(),
    ));
    let source = CustomSource::new(
        store,
        oauth,
        http,
        Arc::new(FakeOverlays(Overlays::default())),
    );

    let err = source
        .connect(ConnectRequest {
            user: &user(),
            target: ConnectTarget::Server(&url(&server_url)),
            connecting: ConnectingFor::Themselves,
        })
        .await
        .unwrap_err();
    assert_eq!(refusal(&err), Some(&SourceRefusal::OAuthNotSupported));
}
