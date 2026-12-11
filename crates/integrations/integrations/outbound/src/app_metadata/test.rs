use super::*;

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

#[test]
fn the_shipped_files_parse() {
    let shipped = ShippedMetadata::load().unwrap();
    assert_eq!(shipped.get(&app("github")).unwrap().name, "GitHub");

    let snapshot = ShippedMetadata::pipedream_snapshot().unwrap();
    assert!(snapshot.apps().count() > 1000);
}

#[test]
fn an_app_with_no_metadata_is_named_from_its_slug() {
    let shipped = ShippedMetadata::parse(
        r#"{"sentry": {"name": "Sentry", "description": "Errors.", "icon_url": null, "categories": ["Developer Tools"]}}"#,
    )
    .unwrap();

    assert_eq!(shipped.app(&app("sentry")).name, "Sentry");
    let unknown = shipped.app(&app("google_drive"));
    assert_eq!(unknown.name, "Google Drive");
    assert_eq!(unknown.description, None);
    assert!(unknown.categories.is_empty());
}

#[test]
fn an_unknown_field_is_refused() {
    assert!(
        ShippedMetadata::parse(
            r#"{"x": {"name": "X", "description": null, "icon_url": null, "extra": 1}}"#
        )
        .is_err()
    );
}
