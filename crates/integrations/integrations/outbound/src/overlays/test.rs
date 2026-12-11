use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

/// The seeded table comes back as the domain's overlays: `sentry` is at its
/// vendor's server, any spelling of that URL finds it, and an app the table
/// does not list is not overlaid.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reads_the_overlay_table(pool: PgPool) {
    let overlays = PgOverlayCatalog::new(pool).overlays().await.unwrap();

    let sentry = ConnectorId::parse("sentry").unwrap();
    assert!(overlays.is_overlaid(&sentry));
    assert!(!overlays.is_overlaid(&ConnectorId::parse("google_sheets").unwrap()));
    assert!(
        overlays
            .apps_at(&ServerUrl::parse("https://mcp.sentry.dev/mcp/").unwrap())
            .any(|app| *app == sentry)
    );
}

/// Apps whose vendor refuses Macro's client (registration or metadata
/// document), checked 2026-11-22: they are served by Pipedream, not overlaid.
const REFUSE_MACRO: &[&str] = &[
    "air",
    "alegra",
    "alpha_vantage",
    "appcues",
    "appsflyer",
    "autom",
    "benzinga",
    "browser_use",
    "browserless",
    "callrail",
    "campaignhq",
    "canva",
    "canva_enterprise",
    "capturekit",
    "caspio",
    "checkout_com",
    "circleci",
    "contacts",
    "crowdstrike_falcon",
    "decodo",
    "dreamdata",
    "easyship",
    "engagebay",
    "enrow",
    "figma",
    "float",
    "foxy",
    "frame",
    "gamma",
    "gatherup",
    "gong",
    "instantly",
    "intercom",
    "kiyoh",
    "knocommerce",
    "leadfeeder",
    "linearb",
    "lusha",
    "nexudus",
    "octave",
    "olostep",
    "omnisend",
    "onfleet",
    "outseta",
    "partnerize",
    "piloterr",
    "pipefy",
    "printify",
    "prismic",
    "pumble",
    "qase",
    "radar",
    "relevance_ai",
    "returnless",
    "richpanel",
    "rudderstack",
    "runpod",
    "salesloft",
    "semrush",
    "sendcloud",
    "shipstation",
    "sign_plus",
    "simplero",
    "skyciv",
    "square",
    "survey_monkey",
    "tapfiliate",
    "trackvia",
    "voice",
    "weglot",
    "writesonic",
];

/// An app whose vendor refuses Macro's client is not overlaid: an overlay row
/// made it unconnectable and hid its Pipedream connections. Figma's server
/// goes with it, so nothing at that URL is an app.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn apps_that_refuse_macro_are_not_overlaid(pool: PgPool) {
    let overlays = PgOverlayCatalog::new(pool).overlays().await.unwrap();

    for slug in REFUSE_MACRO {
        assert!(
            !overlays.is_overlaid(&ConnectorId::parse(slug).unwrap()),
            "{slug} is still overlaid"
        );
    }
    assert!(
        overlays
            .apps_at(&ServerUrl::parse("https://mcp.figma.com/mcp").unwrap())
            .next()
            .is_none()
    );
}

/// ClickUp is served by Pipedream so its grant backs the ClickUp importer's
/// REST reads; nothing at ClickUp's MCP server is an app any more.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn clickup_is_handed_back_to_pipedream(pool: PgPool) {
    let overlays = PgOverlayCatalog::new(pool).overlays().await.unwrap();

    assert!(!overlays.is_overlaid(&ConnectorId::parse("clickup").unwrap()));
    assert!(
        overlays
            .apps_at(&ServerUrl::parse("https://mcp.clickup.com/mcp").unwrap())
            .next()
            .is_none()
    );
}

/// Notion and Linear are served by their vendors' MCP servers while
/// Pipedream cannot serve them: a native row at either server is the app.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn notion_and_linear_are_overlaid(pool: PgPool) {
    let overlays = PgOverlayCatalog::new(pool).overlays().await.unwrap();

    for (slug, server) in [
        ("notion", "https://mcp.notion.com/mcp"),
        ("linear", "https://mcp.linear.app/mcp"),
    ] {
        let app = ConnectorId::parse(slug).unwrap();
        assert!(overlays.is_overlaid(&app), "{slug} is not overlaid");
        assert_eq!(
            overlays
                .apps_at(&ServerUrl::parse(server).unwrap())
                .collect::<Vec<_>>(),
            [&app]
        );
    }
}

/// Every vendor server ships its display metadata, so the catalog lists it
/// under its own name and icon.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_overlaid_app_ships_its_metadata(pool: PgPool) {
    let overlays = PgOverlayCatalog::new(pool).overlays().await.unwrap();
    let shipped = crate::app_metadata::ShippedMetadata::load().unwrap();

    let mut missing: Vec<_> = overlays
        .apps()
        .filter(|app| shipped.get(app).is_none())
        .map(ConnectorId::as_str)
        .collect();
    missing.sort_unstable();
    assert!(
        missing.is_empty(),
        "add these overlaid apps to native_apps.json: {missing:?}"
    );
    assert!(overlays.apps().count() > 400);
}

#[test]
fn an_overlay_server_is_found_by_any_spelling_of_its_url() {
    let overlays = Overlays::new([(
        ConnectorId::parse("sentry").unwrap(),
        ServerUrl::parse("https://mcp.sentry.dev/mcp").unwrap(),
    )]);

    let at = |url: &str| -> Vec<ConnectorId> {
        overlays
            .apps_at(&ServerUrl::parse(url).unwrap())
            .cloned()
            .collect()
    };
    assert_eq!(
        at("https://mcp.sentry.dev/mcp/"),
        vec![ConnectorId::parse("sentry").unwrap()]
    );
    assert!(at("https://mcp.sentry.dev/other").is_empty());
}

#[test]
fn a_shared_server_is_every_app_overlaid_at_it() {
    let url = ServerUrl::parse("https://mcp.example.com/mcp").unwrap();
    let first = ConnectorId::parse("alpha").unwrap();
    let second = ConnectorId::parse("beta").unwrap();

    for rows in [
        vec![(first.clone(), url.clone()), (second.clone(), url.clone())],
        vec![(second.clone(), url.clone()), (first.clone(), url.clone())],
    ] {
        let overlays = Overlays::new(rows);
        let apps: Vec<_> = overlays.apps_at(&url).cloned().collect();

        assert_eq!(apps, vec![first.clone(), second.clone()]);
        assert!(overlays.is_overlaid(&first) && overlays.is_overlaid(&second));
    }
}

/// A row's address decides its source: the built-in directory's addresses
/// (in any spelling, and GitHub's always) are native's, every other one is
/// custom's.
#[test]
fn the_built_in_directory_partitions_the_addresses() {
    let overlays = Overlays::new([(
        ConnectorId::parse("sentry").unwrap(),
        ServerUrl::parse("https://mcp.sentry.dev/mcp").unwrap(),
    )]);
    let built_in = |url: &str| overlays.is_built_in(&ServerUrl::parse(url).unwrap());

    assert!(built_in("https://mcp.sentry.dev/mcp/"));
    assert!(built_in(crate::mcp_servers::models::GITHUB_MCP_SERVER_URL));
    assert!(!built_in("https://mcp.sentry.dev/other"));
    assert!(!built_in("https://wiki.example.com/mcp"));
}
