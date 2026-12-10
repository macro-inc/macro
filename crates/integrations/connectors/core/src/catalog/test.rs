use super::*;

#[test]
fn slack_v2_folds_to_slack_and_other_slugs_stay() {
    assert_eq!(canonical_slug("slack_v2"), "slack");
    assert_eq!(canonical_slug("slack"), "slack");
    assert_eq!(canonical_slug("linear"), "linear");
}

#[test]
fn overlay_server_is_found_by_any_spelling_of_its_url() {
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

#[test]
fn a_product_is_the_provider_listing_its_server() {
    let google = ["drive", "docs", "sheets"].map(str::to_owned);
    let notion: [String; 1] = ["notion".to_owned()];
    let providers = || [("notion-mcp", &notion[..]), ("google", &google[..])];
    let provider =
        |slug: &str| provider_of_product(&ConnectorId::parse(slug).unwrap(), providers());

    assert_eq!(provider("google_drive"), ConnectorId::parse("google").ok());
    assert_eq!(provider("google_sheets"), ConnectorId::parse("google").ok());
    // Not a server Google lists, not `<provider>_<server>`, or the provider
    // itself.
    assert_eq!(provider("google_gmail"), None);
    assert_eq!(provider("googledrive"), None);
    assert_eq!(provider("google"), None);
    assert_eq!(provider("notion"), None);
}

#[test]
fn a_products_possible_providers_are_its_slug_before_each_underscore() {
    let ids = |slug: &str| -> Vec<String> {
        let app = ConnectorId::parse(slug).unwrap();
        product_provider_ids(&app)
            .into_iter()
            .map(str::to_owned)
            .collect()
    };

    assert_eq!(ids("google_drive"), ["google"]);
    assert_eq!(ids("google_search_console"), ["google", "google_search"]);
    assert!(ids("linear").is_empty());
}

#[test]
fn an_apps_display_name_is_its_canonical_slug_in_words() {
    let name = |slug: &str| display_name(&ConnectorId::parse(slug).unwrap());

    assert_eq!(name("asana"), "Asana");
    assert_eq!(name("google_sheets"), "Google Sheets");
    assert_eq!(name("slack_v2"), "Slack");
}

#[test]
fn a_products_name_is_its_server_name_in_words() {
    assert_eq!(product_name("drive"), "Drive");
    assert_eq!(product_name("entra-id"), "Entra ID");
    assert_eq!(product_name("onedrive"), "Onedrive");
}

#[test]
fn search_finds_an_app_by_its_products_and_their_shorthands() {
    let google = ConnectorId::parse("google").unwrap();
    let products = ["Drive".to_owned(), "Docs".to_owned(), "Sheets".to_owned()];
    let finds = |query: &str| search_matches(&google, "Google", &products, query);

    for query in [
        "drive",
        "Drive",
        "google drive",
        "gdrive",
        "docs",
        "sheets",
        "GOOGLE SHEETS",
        "goo",
        "",
    ] {
        assert!(finds(query), "{query:?} should find Google");
    }
    for query in ["slides", "notion", "msdrive"] {
        assert!(!finds(query), "{query:?} should not find Google");
    }

    let microsoft = ConnectorId::parse("microsoft").unwrap();
    let products = [
        "Onedrive".to_owned(),
        "Excel".to_owned(),
        "Entra ID".to_owned(),
    ];
    let finds = |query: &str| search_matches(&microsoft, "Microsoft", &products, query);
    for query in [
        "onedrive",
        "one drive",
        "microsoft excel",
        "excel",
        "entra id",
    ] {
        assert!(finds(query), "{query:?} should find Microsoft");
    }
}

#[test]
fn search_finds_an_app_by_an_alias_slug() {
    let slack = ConnectorId::parse("slack").unwrap();

    assert!(search_matches(&slack, "Slack", &[], "slack_v2"));
    assert!(search_matches(&slack, "Slack", &[], "Sla"));
    assert!(!search_matches(&slack, "Slack", &[], "drive"));
}
