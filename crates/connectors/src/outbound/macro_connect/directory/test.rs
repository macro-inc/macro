use super::*;

const BASE: &str = "https://connect.example";

fn entry(id: &str, name: &str, pipedream_app_slugs: &[&str]) -> wire::CatalogEntry {
    wire::CatalogEntry {
        id: id.to_owned(),
        name: name.to_owned(),
        description: format!("Work with {name}."),
        access: vec!["mcp".to_owned()],
        oauth_client: None,
        mcp_url: format!("https://mcp.{id}.example/mcp"),
        icon_url: Some(format!("/v1/catalog/{id}/icon.svg?v=1")),
        pipedream_app_slugs: pipedream_app_slugs
            .iter()
            .map(|slug| (*slug).to_owned())
            .collect(),
    }
}

fn slugs(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

fn apps() -> Vec<CatalogApp> {
    catalog_apps(
        &[
            entry("airtable", "Airtable", &["airtable_oauth"]),
            entry("google_drive", "Google Drive", &["google_drive"]),
            entry("google_sheets", "Google Sheets", &["google_sheets"]),
            entry("autodesk", "Autodesk", &[]),
        ],
        BASE,
    )
}

#[test]
fn an_app_is_listed_under_the_slug_macro_addresses_it_by() {
    let apps = apps();

    let ids: Vec<&str> = apps.iter().map(|app| app.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "airtable_oauth",
            "google_drive",
            "google_sheets",
            "autodesk"
        ]
    );
}

#[test]
fn an_app_keeps_connects_name_description_and_icon() {
    let drive = apps().into_iter().nth(1).unwrap();

    assert_eq!(drive.name, "Google Drive");
    assert_eq!(
        drive.description.as_deref(),
        Some("Work with Google Drive.")
    );
    assert_eq!(
        drive.icon_url.as_deref(),
        Some("https://connect.example/v1/catalog/google_drive/icon.svg?v=1")
    );
}

#[test]
fn an_alias_folds_into_its_app_and_is_listed_once() {
    let apps = catalog_apps(
        &[
            entry("slack", "Slack", &["slack_v2", "slack"]),
            entry("slack_legacy", "Slack (old)", &["slack"]),
        ],
        BASE,
    );

    let ids: Vec<&str> = apps.iter().map(|app| app.id.as_str()).collect();
    assert_eq!(ids, ["slack"]);
    assert_eq!(apps[0].name, "Slack");
}

#[test]
fn garbage_entries_are_left_out_not_fatal() {
    let mut no_icon = entry("linear", "Linear", &["linear"]);
    no_icon.icon_url = Some("javascript:alert(1)".to_owned());
    no_icon.description = "  ".to_owned();

    let apps = catalog_apps(
        &[
            entry("Not A Slug", "Broken", &["Not A Slug"]),
            entry("", "Empty", &[]),
            no_icon,
        ],
        BASE,
    );

    assert_eq!(apps.len(), 1);
    assert_eq!(apps[0].id.as_str(), "linear");
    assert_eq!(apps[0].icon_url, None);
    assert_eq!(apps[0].description, None);
}

#[test]
fn an_absolute_https_icon_is_kept() {
    let mut hosted = entry("notion", "Notion", &["notion"]);
    hosted.icon_url = Some("https://cdn.example/notion.svg".to_owned());

    let apps = catalog_apps(&[hosted], BASE);

    assert_eq!(
        apps[0].icon_url.as_deref(),
        Some("https://cdn.example/notion.svg")
    );
}

#[test]
fn search_matches_name_or_slug_ignoring_case() {
    let by_name = page_of(apps(), Some("GOOGLE"), None, 20).unwrap();
    let by_slug = page_of(apps(), Some("oauth"), None, 20).unwrap();
    let nothing = page_of(apps(), Some("figma"), None, 20).unwrap();

    assert_eq!(slugs(&by_name), ["google_drive", "google_sheets"]);
    assert_eq!(slugs(&by_slug), ["airtable_oauth"]);
    assert_eq!(nothing, CatalogPage::default());
}

#[test]
fn pages_follow_their_cursor_to_the_end() {
    let first = page_of(apps(), None, None, 3).unwrap();
    let second = page_of(apps(), None, first.next_cursor.as_deref(), 3).unwrap();

    assert_eq!(
        slugs(&first),
        ["airtable_oauth", "google_drive", "google_sheets"]
    );
    assert_eq!(first.next_cursor.as_deref(), Some("connect:3"));
    assert_eq!(slugs(&second), ["autodesk"]);
    assert_eq!(second.next_cursor, None);
}

#[test]
fn a_cursor_that_is_not_connects_is_refused() {
    assert!(page_of(apps(), None, Some("pipedream-cursor"), 3).is_err());
    assert!(page_of(apps(), None, Some("connect:many"), 3).is_err());
}

#[test]
fn a_cursor_past_the_end_is_an_empty_last_page() {
    let page = page_of(apps(), None, Some("connect:40"), 3).unwrap();

    assert_eq!(page, CatalogPage::default());
}
