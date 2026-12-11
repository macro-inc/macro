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
}

#[test]
fn search_finds_an_app_by_its_slug() {
    let slack = ConnectorId::parse("slack_v2").unwrap();

    assert!(search_matches(&slack, "Slack", &[], "slack_v2"));
    assert!(search_matches(&slack, "Slack", &[], "Sla"));
    assert!(!search_matches(&slack, "Slack", &[], "drive"));
}
