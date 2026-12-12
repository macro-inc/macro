use super::*;

#[test]
fn search_finds_google_and_microsoft_by_what_their_descriptions_name() {
    let google = ConnectorId::parse("google").unwrap();
    let microsoft = ConnectorId::parse("microsoft").unwrap();
    let google_finds = |query: &str| {
        search_matches(
            &google,
            "Google Drive, Docs & Sheets",
            Some(
                "Files in Google Drive, documents in Google Docs and spreadsheets in Google \
                 Sheets, through one Google account.",
            ),
            query,
        )
    };
    let microsoft_finds = |query: &str| {
        search_matches(
            &microsoft,
            "Microsoft OneDrive, Excel & SharePoint",
            Some(
                "Files in OneDrive and SharePoint, Excel workbooks, OneNote notebooks, \
                 Bookings calendars and Entra ID directory users, through one Microsoft work \
                 or school account.",
            ),
            query,
        )
    };

    for query in [
        "drive",
        "Drive",
        "google drive",
        "docs",
        "sheets",
        "GOOGLE SHEETS",
        "goo",
        "",
    ] {
        assert!(google_finds(query), "{query:?} should find Google");
    }
    for query in [
        "excel",
        "onedrive",
        "sharepoint",
        "onenote",
        "bookings",
        "entra id",
    ] {
        assert!(microsoft_finds(query), "{query:?} should find Microsoft");
    }
    for query in ["slides", "notion", "excel"] {
        assert!(!google_finds(query), "{query:?} should not find Google");
    }
}

#[test]
fn search_finds_an_app_by_its_slug() {
    let slack = ConnectorId::parse("slack_v2").unwrap();

    assert!(search_matches(&slack, "Slack", None, "slack_v2"));
    assert!(search_matches(&slack, "Slack", None, "Sla"));
    assert!(!search_matches(&slack, "Slack", None, "drive"));
}

#[test]
fn search_finds_an_app_from_the_start_of_a_word_of_its_description() {
    let google = ConnectorId::parse("google").unwrap();
    let description = Some(
        "Files in Google Drive, documents in Google Docs and spreadsheets in Google Sheets, \
         through one Google account.",
    );
    let found =
        |query: &str| search_match(&google, "Google Drive, Docs & Sheets", description, query);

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
