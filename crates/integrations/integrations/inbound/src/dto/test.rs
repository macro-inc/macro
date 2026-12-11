use super::*;
use integrations_core::models::{Status, Surfaces};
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

/// A provider declaring `key` on the wire.
fn provider(key: &'static str) -> Provider {
    Provider {
        key,
        name: key,
        third_party: key != "macro" && key != "custom",
    }
}

const MACRO: &str = "macro";

#[test]
fn an_app_key_is_its_slug() {
    assert_eq!(key_string(&app("linear")), "app/linear");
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
        provider("nango"),
    )
    .with_icon(Some("https://linear.app/icon.png".to_owned()));
    let importable =
        Importable::new().with(ConnectorId::parse("linear").unwrap(), ImportSurface::Api);

    let body =
        serde_json::to_value(ConnectorResponse::new(&connector, &importable).unwrap()).unwrap();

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
            "source": "nango",
            "iconUrl": "https://linear.app/icon.png",
        })
    );
}

#[test]
fn every_server_names_its_source_on_the_wire() {
    let wire =
        |key| serde_json::to_value(ConnectorSource::try_from(provider(key)).unwrap()).unwrap();

    for key in ["macro", "nango", "pipedream", "composio", "custom"] {
        assert_eq!(wire(key), json!(key));
    }
}

#[test]
fn a_provider_key_the_api_does_not_know_fails_loudly() {
    let connector = Connector::new(
        app("linear"),
        "Linear".to_owned(),
        Status::Connected,
        true,
        Surfaces::new(true, false),
        provider("someday"),
    );

    assert!(ConnectorSource::try_from(provider("someday")).is_err());
    assert!(ConnectorResponse::new(&connector, &Importable::new()).is_err());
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
            provider(MACRO),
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
        provider("custom"),
    );

    let body =
        serde_json::to_value(ConnectorResponse::new(&connector, &Importable::new()).unwrap())
            .unwrap();

    assert_eq!(
        body["target"],
        json!({"type": "server", "url": "https://mcp.example.com/mcp"})
    );
    assert_eq!(body["status"], "connected");
    // A server added by URL is custom unless told otherwise.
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
            provider(MACRO),
        )
    };
    let api_only = connector("google_drive", Surfaces::new(false, true).downloading(true));
    // An API that cannot download file contents.
    let no_downloads = connector("google_drive", Surfaces::new(false, true));
    let mcp_only = connector("google_drive", Surfaces::new(true, false));

    let off = importable.for_user(|_| false);
    let on = importable.for_user(|flag| flag.key() == "enable-google-drive-import");

    assert_eq!(
        importable
            .flags()
            .map(|flag| flag.key())
            .collect::<Vec<_>>(),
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
    use integrations_core::models::VendorRevocation;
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
        notices: Vec::new(),
        provider: provider("pipedream"),
    };

    let body = |surfaces| {
        serde_json::to_value(CatalogAppResponse::try_from(catalog_app(surfaces)).unwrap()).unwrap()
    };
    let api_only = body(Some(Surfaces::new(false, true)));
    let unknown = body(None);

    assert_eq!(api_only["surfaces"], json!({"mcp": false, "api": true}));
    assert!(unknown.get("surfaces").is_none());
}

fn notice(kind: NoticeKind, message: Option<&str>) -> Notice {
    Notice {
        kind,
        message: message.map(str::to_owned),
    }
}

#[test]
fn a_connector_lists_its_notices_and_omits_them_when_none() {
    let connector = || {
        Connector::new(
            app("linear"),
            "Linear".to_owned(),
            Status::Connected,
            true,
            Surfaces::new(true, false),
            provider(MACRO),
        )
    };
    let body = |connector: Connector| {
        serde_json::to_value(ConnectorResponse::new(&connector, &Importable::new()).unwrap())
            .unwrap()
    };

    let quiet = body(connector());
    let noticed = body(connector().with_notices(vec![
        notice(NoticeKind::Outage, Some("Linear is slow today.")),
        notice(NoticeKind::UpgradeAvailable, None),
        // Only catalog entries say this; a connection never shows it.
        notice(NoticeKind::Unavailable, None),
    ]));
    let must = body(connector().with_notices(vec![notice(NoticeKind::MustReconnect, None)]));

    assert!(quiet.get("notices").is_none());
    assert_eq!(
        noticed["notices"],
        json!([
            {"kind": "outage", "message": "Linear is slow today."},
            {"kind": "upgradeAvailable"},
        ])
    );
    assert_eq!(must["notices"], json!([{"kind": "mustReconnect"}]));
}

#[test]
fn a_catalog_app_shows_only_the_notices_a_catalog_entry_can_carry() {
    let catalog_app = |notices| CatalogApp {
        id: ConnectorId::parse("linear").unwrap(),
        name: "Linear".to_owned(),
        description: None,
        icon_url: None,
        categories: Vec::new(),
        products: Vec::new(),
        surfaces: None,
        availability: Availability::Unavailable,
        notices,
        provider: provider(MACRO),
    };
    let body = |notices| {
        serde_json::to_value(CatalogAppResponse::try_from(catalog_app(notices)).unwrap()).unwrap()
    };

    let unavailable = body(vec![notice(NoticeKind::Unavailable, None)]);
    let outage = body(vec![notice(NoticeKind::Outage, Some("Down for a bit."))]);
    let none = body(Vec::new());
    // Only connections say these.
    let connection_only = body(vec![
        notice(NoticeKind::UpgradeAvailable, None),
        notice(NoticeKind::MustReconnect, None),
    ]);

    assert_eq!(unavailable["availability"], "unavailable");
    assert_eq!(unavailable["notices"], json!([{"kind": "unavailable"}]));
    assert_eq!(
        outage["notices"],
        json!([{"kind": "outage", "message": "Down for a bit."}])
    );
    for body in [none, connection_only] {
        assert!(body.get("notices").is_none());
    }
}

#[test]
fn a_catalog_app_always_names_its_source() {
    let catalog_app = |key| CatalogApp {
        id: ConnectorId::parse("hubspot").unwrap(),
        name: "HubSpot".to_owned(),
        description: None,
        icon_url: None,
        categories: Vec::new(),
        products: Vec::new(),
        surfaces: None,
        availability: Availability::Available,
        notices: Vec::new(),
        provider: provider(key),
    };
    let source = |key| {
        serde_json::to_value(CatalogAppResponse::try_from(catalog_app(key)).unwrap()).unwrap()
            ["source"]
            .clone()
    };

    assert_eq!(source("nango"), "nango");
    assert_eq!(source(MACRO), "macro");
    assert!(CatalogAppResponse::try_from(catalog_app("someday")).is_err());
}

#[test]
fn a_catalog_app_shows_its_source_beside_its_notice() {
    let app = CatalogApp {
        id: ConnectorId::parse("linear").unwrap(),
        name: "Linear".to_owned(),
        description: None,
        icon_url: None,
        categories: Vec::new(),
        products: Vec::new(),
        surfaces: None,
        availability: Availability::Available,
        notices: vec![notice(NoticeKind::Outage, None)],
        provider: provider("composio"),
    };

    let body = serde_json::to_value(CatalogAppResponse::try_from(app).unwrap()).unwrap();

    assert_eq!(body["source"], "composio");
    assert_eq!(body["availability"], "available");
    assert_eq!(body["notices"], json!([{"kind": "outage"}]));
}
