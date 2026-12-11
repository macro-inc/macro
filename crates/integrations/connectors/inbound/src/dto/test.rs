use super::*;
use connectors_core::models::{Status, Surfaces};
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
fn a_connector_serializes_who_serves_it() {
    let connector = Connector::new(
        app("linear"),
        "Linear".to_owned(),
        Status::NeedsReauth,
        true,
        Surfaces::new(true, true),
        Provider::Nango,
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
            "temporarilyUnavailable": false,
            "source": "nango",
        })
    );
}

#[test]
fn every_server_names_its_source_on_the_wire() {
    let wire = |served_by| serde_json::to_value(ConnectorSource::from(served_by)).unwrap();

    assert_eq!(wire(Provider::Macro), json!("macro"));
    assert_eq!(wire(Provider::Nango), json!("nango"));
    assert_eq!(wire(Provider::Pipedream), json!("pipedream"));
    assert_eq!(wire(Provider::Composio), json!("composio"));
    assert_eq!(wire(Provider::Custom), json!("custom"));
}

#[test]
fn import_needs_the_surface_the_import_reads() {
    let importable = Importable::new()
        .with(ConnectorId::parse("notion").unwrap(), ImportSurface::Api)
        .with(ConnectorId::parse("slack").unwrap(), ImportSurface::Mcp);
    let connector = |key, surfaces| {
        Connector::new(
            key,
            "x".to_owned(),
            Status::Connected,
            true,
            surfaces,
            Provider::Macro,
        )
    };

    let mcp_only = Surfaces::new(true, false);
    assert!(!importable.available(&connector(app("notion"), mcp_only)));
    assert!(importable.available(&connector(app("slack"), mcp_only)));
    assert!(!importable.available(&connector(app("linear"), Surfaces::new(true, true))));
    assert!(!importable.available(&connector(server("https://mcp.notion.com/mcp"), mcp_only)));
}

#[test]
fn a_server_connector_names_its_url() {
    let connector = Connector::new(
        server("https://mcp.example.com/mcp"),
        "Example".to_owned(),
        Status::Connected,
        true,
        Surfaces::new(true, false),
        Provider::Custom,
    );

    let body =
        serde_json::to_value(ConnectorResponse::new(&connector, &Importable::new())).unwrap();

    assert_eq!(
        body["target"],
        json!({"type": "server", "url": "https://mcp.example.com/mcp"})
    );
    assert_eq!(body["status"], "connected");
    assert_eq!(body["source"], "custom");
}

#[test]
fn connect_steps_name_the_dialog_never_the_source() {
    let open = ConnectStepResponse::from(ConnectStep::OpenUrl(
        url::Url::parse("https://connect.example.com/start?x=1").unwrap(),
    ));
    let dialog = ConnectStepResponse::from(ConnectStep::EmbeddedDialog {
        token: "ctok_1".to_owned(),
        expires_at: "2026-11-22T00:00:00Z".to_owned(),
        link: url::Url::parse("https://connect.example.com/link").unwrap(),
    });
    let nango = ConnectStepResponse::from(ConnectStep::NangoConnect {
        token: "nc_1".to_owned(),
        expires_at: "2026-12-08T12:30:00Z".to_owned(),
        link: url::Url::parse("https://connect.nango.dev/?session_token=nc_1").unwrap(),
    });

    assert_eq!(
        serde_json::to_value(open).unwrap(),
        json!({"type": "openUrl", "url": "https://connect.example.com/start?x=1"})
    );
    assert_eq!(
        serde_json::to_value(dialog).unwrap(),
        json!({
            "type": "embeddedDialog",
            "token": "ctok_1",
            "expiresAt": "2026-11-22T00:00:00Z",
            "link": "https://connect.example.com/link",
        })
    );
    assert_eq!(
        serde_json::to_value(nango).unwrap(),
        json!({
            "type": "nangoConnect",
            "token": "nc_1",
            "expiresAt": "2026-12-08T12:30:00Z",
            "link": "https://connect.nango.dev/?session_token=nc_1",
        })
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
            feature_flags_core::flags::ENABLE_GOOGLE_DRIVE_IMPORT,
        );
    let connector = |slug, surfaces| {
        Connector::new(
            app(slug),
            "x".to_owned(),
            Status::Connected,
            true,
            surfaces,
            Provider::Macro,
        )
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

#[test]
fn a_removal_says_what_happened_at_the_vendor() {
    use connectors_core::models::VendorRevocation;
    let body = |revocation: Option<VendorRevocation>| {
        serde_json::to_value(RemovedResponse {
            vendor_revoke: revocation.map(Into::into),
        })
        .unwrap()
    };
    assert_eq!(
        body(Some(VendorRevocation::NotRevocable)),
        serde_json::json!({"vendorRevoke": "notRevocable"})
    );
    assert_eq!(body(None), serde_json::json!({"vendorRevoke": null}));
}

#[test]
fn a_catalog_app_says_what_it_offers_only_when_its_source_does() {
    let catalog_app = |surfaces| CatalogApp {
        id: ConnectorId::parse("notion-api").unwrap(),
        name: "Notion API".to_owned(),
        description: None,
        icon_url: None,
        categories: Vec::new(),
        products: Vec::new(),
        surfaces,
        availability: Availability::Available,
        provider: Provider::Macro,
    };

    let api_only = serde_json::to_value(CatalogAppResponse::from(catalog_app(Some(
        Surfaces::new(false, true),
    ))))
    .unwrap();
    let unknown = serde_json::to_value(CatalogAppResponse::from(catalog_app(None))).unwrap();

    assert_eq!(api_only["surfaces"], json!({"mcp": false, "api": true}));
    assert!(unknown.get("surfaces").is_none());
}

#[test]
fn a_catalog_app_always_names_its_source() {
    let catalog_app = |served_by| CatalogApp {
        id: ConnectorId::parse("hubspot").unwrap(),
        name: "HubSpot".to_owned(),
        description: None,
        icon_url: None,
        categories: Vec::new(),
        products: Vec::new(),
        surfaces: None,
        availability: Availability::Available,
        provider: served_by,
    };
    let source = |served_by| {
        serde_json::to_value(CatalogAppResponse::from(catalog_app(served_by))).unwrap()["source"]
            .clone()
    };

    assert_eq!(source(Provider::Nango), "nango");
    assert_eq!(source(Provider::Macro), "macro");
}
