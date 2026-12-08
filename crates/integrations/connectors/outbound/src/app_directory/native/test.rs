use super::*;

#[test]
fn the_shipped_metadata_parses() {
    let shipped = ShippedMetadata::load().unwrap();

    let github = shipped.get(&ConnectorId::github()).unwrap();
    assert_eq!(github.name, "GitHub");
}

#[test]
fn a_slug_with_no_metadata_is_named_from_the_slug() {
    assert_eq!(name_from_slug("google_drive"), "Google Drive");
    assert_eq!(name_from_slug("ai-ml_api"), "Ai Ml Api");
}

fn listed(slug: &str, name: &str) -> CatalogApp {
    CatalogApp {
        id: ConnectorId::parse(slug).unwrap(),
        name: name.to_owned(),
        description: None,
        icon_url: None,
        categories: Vec::new(),
    }
}

fn ids(page: &CatalogPage) -> Vec<&str> {
    page.apps.iter().map(|app| app.id.as_str()).collect()
}

#[test]
fn search_matches_name_or_slug_and_pages_by_offset() {
    let apps = vec![
        listed("alpha", "Alpha"),
        listed("beta", "Beta"),
        listed("github", "GitHub"),
        listed("sentry", "Sentry"),
        listed("zeta_app", "Zeta App"),
    ];

    let by_name = page(apps.clone(), Some("zeta app"), None, 20).unwrap();
    let by_slug = page(apps.clone(), Some("zeta_"), None, 20).unwrap();
    let first = page(apps.clone(), None, None, 2).unwrap();
    let second = page(apps.clone(), None, first.next_cursor.as_deref(), 2).unwrap();
    let last = page(apps.clone(), None, second.next_cursor.as_deref(), 2).unwrap();

    assert_eq!(ids(&by_name), vec!["zeta_app"]);
    assert_eq!(ids(&by_slug), vec!["zeta_app"]);
    assert_eq!(ids(&first), vec!["alpha", "beta"]);
    assert_eq!(ids(&second), vec!["github", "sentry"]);
    assert_eq!(ids(&last), vec!["zeta_app"]);
    assert_eq!(last.next_cursor, None);
    assert!(page(apps, None, Some("not-a-number"), 2).is_err());
}
