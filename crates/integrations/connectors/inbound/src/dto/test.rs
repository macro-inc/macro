use super::*;
use connectors_core::models::{Status, Surfaces};
use serde_json::Value;
use serde_json::json;

fn path(kind: ConnectorKind, id: &str) -> ConnectorPath {
    ConnectorPath {
        kind,
        id: id.to_owned(),
    }
}

fn app(slug: &str) -> ConnectorKey {
    ConnectorKey::App(ConnectorId::parse(slug).unwrap())
}

fn server(url: &str) -> ConnectorKey {
    ConnectorKey::Server(ServerUrl::parse(url).unwrap())
}

#[test]
fn an_app_key_is_its_slug() {
    assert_eq!(key_string(&app("linear")), "app/linear");
    assert_eq!(key_string(&app("slack_v2")), "app/slack");
}

#[test]
fn a_server_key_is_its_url_in_base64url() {
    assert_eq!(
        key_string(&server("https://mcp.example.com/mcp/")),
        "server/aHR0cHM6Ly9tY3AuZXhhbXBsZS5jb20vbWNw"
    );
}

#[test]
fn keys_round_trip_through_their_path() {
    for key in [
        app("linear"),
        app("google_sheets"),
        server("https://mcp.example.com/mcp?team=a&b=c"),
        server("http://localhost:8080/sse"),
    ] {
        let string = key_string(&key);
        let (kind, id) = string.split_once('/').unwrap();
        let kind: ConnectorKind = serde_json::from_value(json!(kind)).unwrap();

        assert!(
            id.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'),
            "{string} is not URL-safe"
        );
        assert_eq!(path(kind, id).key().unwrap(), key);
    }
}

#[test]
fn malformed_keys_are_refused() {
    assert!(matches!(
        path(ConnectorKind::App, "Not A Slug").key(),
        Err(InvalidKey::App(_))
    ));
    assert!(matches!(
        path(ConnectorKind::Server, "not base64!").key(),
        Err(InvalidKey::Encoding)
    ));
    // `ftp://example.com`
    assert!(matches!(
        path(ConnectorKind::Server, "ZnRwOi8vZXhhbXBsZS5jb20").key(),
        Err(InvalidKey::Server(_))
    ));
}

#[test]
fn a_connector_serializes_without_any_source() {
    let connector = Connector::new(
        app("linear"),
        "Linear".to_owned(),
        Status::NeedsReauth,
        true,
        Surfaces::new(true, true),
    );
    let importable =
        Importable::new().with(ConnectorId::parse("linear").unwrap(), ImportSurface::Api);

    let body = serde_json::to_value(ConnectorResponse::new(&connector, &importable)).unwrap();

    assert_eq!(
        body,
        json!({
            "key": "app/linear",
            "target": {"type": "app", "slug": "linear"},
            "name": "Linear",
            "status": "needsReauth",
            "connectable": true,
            "mcp": true,
            "api": true,
            "importAvailable": true,
            "importConnectable": false,
            "accountLabel": null,
        })
    );
}

/// The account a connection is signed in to is shown when its source knows
/// it.
#[test]
fn a_connector_carries_its_account_label() {
    let connector = Connector::new(
        app("linear"),
        "Linear".to_owned(),
        Status::Connected,
        true,
        Surfaces::new(true, true),
    )
    .with_account_label(Some("someone@example.com".to_owned()));

    let body =
        serde_json::to_value(ConnectorResponse::new(&connector, &Importable::new())).unwrap();

    assert_eq!(body["accountLabel"], "someone@example.com");
}

#[test]
fn import_needs_the_surface_the_import_reads() {
    let importable = Importable::new()
        .with(ConnectorId::parse("notion").unwrap(), ImportSurface::Api)
        .with(ConnectorId::parse("slack").unwrap(), ImportSurface::Mcp);
    let connector =
        |key, surfaces| Connector::new(key, "x".to_owned(), Status::Connected, true, surfaces);

    let mcp_only = Surfaces::new(true, false);
    assert!(!importable.available(&connector(app("notion"), mcp_only)));
    assert!(importable.available(&connector(app("slack"), mcp_only)));
    assert!(!importable.available(&connector(app("linear"), Surfaces::new(true, true))));
    assert!(!importable.available(&connector(server("https://mcp.notion.com/mcp"), mcp_only)));
}

/// An app connected through its MCP provider whose import reads the REST
/// API can be connected again for the import; one whose import reads MCP,
/// or whose source has no API to add, cannot.
#[test]
fn import_connectable_when_connecting_adds_the_api_the_import_reads() {
    let importable = Importable::new()
        .with(ConnectorId::parse("notion").unwrap(), ImportSurface::Api)
        .with(ConnectorId::parse("slack").unwrap(), ImportSurface::Mcp);
    let mcp_only = |slug, adds| {
        Connector::new(
            app(slug),
            "x".to_owned(),
            Status::Connected,
            true,
            Surfaces::new(true, false),
        )
        .with_api_by_connecting(adds)
    };
    let body = |connector: &Connector| {
        serde_json::to_value(ConnectorResponse::new(connector, &importable)).unwrap()
    };

    let notion = body(&mcp_only("notion", true));
    assert_eq!(notion["importAvailable"], false);
    assert_eq!(notion["importConnectable"], true);
    assert_eq!(body(&mcp_only("notion", false))["importConnectable"], false);
    assert_eq!(body(&mcp_only("slack", true))["importConnectable"], false);
    // A connection that already has the API has nothing to add.
    let both = Connector::new(
        app("notion"),
        "x".to_owned(),
        Status::Connected,
        true,
        Surfaces::new(true, true),
    )
    .with_api_by_connecting(true);
    assert_eq!(body(&both)["importConnectable"], false);
}

/// A connect's body names what it is for; every field is optional. An
/// import's connect asks for the surface the app's importer reads.
#[test]
fn a_start_connect_request_reads_its_surface() {
    let importable = Importable::new()
        .with(ConnectorId::parse("notion").unwrap(), ImportSurface::Api)
        .with(ConnectorId::parse("slack").unwrap(), ImportSurface::Mcp)
        .with(
            ConnectorId::parse("google_drive").unwrap(),
            ImportSurface::DownloadApi,
        );
    let read = |body: Value, key: &ConnectorKey| {
        serde_json::from_value::<StartConnectRequest>(body)
            .map(|request| request.surface.and_then(|s| s.resolve(key, &importable)))
    };
    let notion = app("notion");

    assert_eq!(
        read(json!({"surface": "api"}), &app("slack")).unwrap(),
        Some(ConnectSurface::Api)
    );
    assert_eq!(
        read(json!({"surface": "mcp"}), &notion).unwrap(),
        Some(ConnectSurface::Mcp)
    );
    assert_eq!(read(json!({}), &notion).unwrap(), None);
    assert!(read(json!({"surface": "Api"}), &notion).is_err());

    let import = || json!({"surface": "import"});
    assert_eq!(read(import(), &notion).unwrap(), Some(ConnectSurface::Api));
    assert_eq!(
        read(import(), &app("google_drive")).unwrap(),
        Some(ConnectSurface::Api)
    );
    assert_eq!(
        read(import(), &app("slack")).unwrap(),
        Some(ConnectSurface::Mcp)
    );
    // No importer, or a server: the app's default.
    assert_eq!(read(import(), &app("asana")).unwrap(), None);
    assert_eq!(
        read(import(), &server("https://mcp.example.com/mcp")).unwrap(),
        None
    );
}

#[test]
fn a_server_connector_names_its_url() {
    let connector = Connector::new(
        server("https://mcp.example.com/mcp"),
        "Example".to_owned(),
        Status::Connected,
        true,
        Surfaces::new(true, false),
    );

    let body =
        serde_json::to_value(ConnectorResponse::new(&connector, &Importable::new())).unwrap();

    assert_eq!(
        body["target"],
        json!({"type": "server", "url": "https://mcp.example.com/mcp"})
    );
    assert_eq!(body["status"], "connected");
}

#[test]
fn connect_steps_never_say_whose_flow_they_are() {
    let open = ConnectStepResponse::from(ConnectStep::OpenUrl(
        url::Url::parse("https://connect.example.com/start?x=1").unwrap(),
    ));

    assert_eq!(
        serde_json::to_value(open).unwrap(),
        json!({"type": "openUrl", "url": "https://connect.example.com/start?x=1"})
    );
}

#[test]
fn a_flagged_import_changes_surface_only_for_users_with_its_flag_on() {
    let drive = || ConnectorId::parse("google_drive").unwrap();
    let importable = Importable::new()
        .with(ConnectorId::parse("hubspot").unwrap(), ImportSurface::Mcp)
        .with(drive(), ImportSurface::Mcp)
        .with_flagged(
            drive(),
            ImportSurface::DownloadApi,
            "enable-google-drive-import",
        );
    let connector = |slug, surfaces| {
        Connector::new(app(slug), "x".to_owned(), Status::Connected, true, surfaces)
    };
    let api_only = connector("google_drive", Surfaces::new(false, true).downloading(true));
    // An API that cannot download file contents.
    let no_downloads = connector("google_drive", Surfaces::new(false, true));
    let mcp_only = connector("google_drive", Surfaces::new(true, false));

    let off = importable.for_user(|_| false);
    let on = importable.for_user(|flag| flag == "enable-google-drive-import");

    assert_eq!(
        importable.flags().collect::<Vec<_>>(),
        ["enable-google-drive-import"]
    );
    // Off: the agent-led import over MCP, as before the flag.
    assert!(off.available(&mcp_only));
    assert!(!off.available(&api_only));
    assert!(off.available(&connector("hubspot", Surfaces::new(true, false))));
    // On: the reviewed import over the REST API.
    assert!(on.available(&api_only));
    assert!(!on.available(&no_downloads));
    assert!(!on.available(&mcp_only));
    assert!(on.available(&connector("hubspot", Surfaces::new(true, false))));
}

/// A removal says what became of the grant, in the API's casing.
#[test]
fn a_removal_names_what_became_of_the_grant() {
    use connectors_core::models::Revocation;

    for (revocation, shown) in [
        (Revocation::Revoked, "revoked"),
        (Revocation::NotRevocable, "notRevocable"),
        (Revocation::Failed, "failed"),
    ] {
        let body = serde_json::to_value(RemovedConnectorResponse {
            revocation: revocation.into(),
        })
        .unwrap();
        assert_eq!(body, json!({ "revocation": shown }));
    }
}
