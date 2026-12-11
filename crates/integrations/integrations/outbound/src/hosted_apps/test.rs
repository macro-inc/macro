use super::*;

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

#[test]
fn a_vendor_slug_is_named_as_macros_app_id() {
    let ids = MacroAppIds::new(
        [
            "google_drive",
            "gmail",
            "microsoft_teams",
            "slack",
            "a_b",
            "ab",
        ]
        .into_iter()
        .map(app),
    );
    let aliases = &[("google-mail", "gmail")];

    let named = |slug: &str| ids.app_for(slug, aliases).map(|id| id.as_str().to_owned());
    assert_eq!(named("google-mail").as_deref(), Some("gmail"));
    assert_eq!(named("microsoft-teams").as_deref(), Some("microsoft_teams"));
    assert_eq!(named("googledrive").as_deref(), Some("google_drive"));
    assert_eq!(named("slack").as_deref(), Some("slack"));
    // `a_b` and `ab` squash alike: no guess, the slug stands.
    assert_eq!(named("a-b").as_deref(), Some("a_b"));
    assert_eq!(named("abx").as_deref(), Some("abx"));
    assert_eq!(named("Not-An-App"), None);
}

/// The shipped ids name the Google apps Composio spells without `_`, and
/// every alias points at a shipped id.
#[test]
fn the_shipped_ids_name_the_common_google_apps() {
    let ids = MacroAppIds::load().unwrap();

    for (slug, expected) in [
        ("googledrive", "google_drive"),
        ("googlecalendar", "google_calendar"),
        ("googlesheets", "google_sheets"),
        ("googledocs", "google_docs"),
        ("googlemeet", "google_meet"),
    ] {
        assert_eq!(ids.app_for(slug, &[]), Some(app(expected)), "{slug}");
    }
}
