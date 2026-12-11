use super::*;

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
    let finds = |query: &str| search_matches(&google, "Google", None, &products, query);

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
}

#[test]
fn search_finds_an_app_by_its_slug() {
    let slack = ConnectorId::parse("slack_v2").unwrap();

    assert!(search_matches(&slack, "Slack", None, &[], "slack_v2"));
    assert!(search_matches(&slack, "Slack", None, &[], "Sla"));
    assert!(!search_matches(&slack, "Slack", None, &[], "drive"));
}

#[test]
fn search_finds_an_app_from_the_start_of_a_word_of_its_description() {
    let google = ConnectorId::parse("google").unwrap();
    let description = Some(
        "Files in Google Drive, documents in Google Docs and spreadsheets in Google Sheets, \
         through one Google account.",
    );
    let found = |query: &str| {
        search_match(
            &google,
            "Google Drive, Docs & Sheets",
            description,
            &[],
            query,
        )
    };

    assert_eq!(found("sheets"), Some(SearchMatch::Name));
    for query in [
        "spreadsheets",
        "spreadsheet",
        "documents in google",
        "Files",
    ] {
        assert_eq!(
            found(query),
            Some(SearchMatch::Description),
            "{query:?} should find Google by its description"
        );
    }
    for query in ["readsheet", "ocuments", "notion"] {
        assert_eq!(found(query), None, "{query:?} should not find Google");
    }
}

#[test]
fn a_page_lists_apps_found_by_name_before_those_found_by_description() {
    let app = |id: &str, name: &str, description: &str| CatalogApp {
        id: ConnectorId::parse(id).unwrap(),
        name: name.to_owned(),
        description: Some(description.to_owned()),
        icon_url: None,
        categories: Vec::new(),
        products: Vec::new(),
        surfaces: None,
        availability: Availability::Available,
        notices: Vec::new(),
        provider: crate::source::Provider {
            key: "macro",
            name: "Macro",
            third_party: false,
        },
    };
    let apps = vec![
        app("asana", "Asana", "Projects; posts to Slack channels."),
        app("slack", "Slack", "Team messaging."),
    ];

    let page = page(apps, Some("slack"), None, 10).unwrap();

    let ids: Vec<&str> = page.apps.iter().map(|app| app.id.as_str()).collect();
    assert_eq!(ids, ["slack", "asana"]);
}
