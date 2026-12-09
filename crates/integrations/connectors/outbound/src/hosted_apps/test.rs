use super::*;

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn apps(slugs: &[&str]) -> Arc<dyn AppsAbove> {
    Arc::new(HostedApps::new(slugs.iter().map(|slug| app(slug))))
}

/// Each pair in the order: the lower source's duplicate is skipped, its own
/// app kept.
#[tokio::test]
async fn a_lower_sources_duplicate_is_skipped() {
    let served = Above::new()
        .with(SourceKind::ConnectV2, apps(&["linear"]))
        .with(SourceKind::Nango, apps(&["linear", "hubspot"]))
        .read()
        .await;

    // Macro's own over each hosted source.
    assert!(!served.keeps(&ConnectorId::github(), SourceKind::Nango));
    assert!(!served.keeps(&ConnectorId::github(), SourceKind::Composio));
    // The connector over Nango and Composio.
    assert!(!served.keeps(&app("linear"), SourceKind::Nango));
    assert!(!served.keeps(&app("linear"), SourceKind::Composio));
    // Nango over Composio.
    assert!(!served.keeps(&app("hubspot"), SourceKind::Composio));
    // An app no source above serves is kept.
    assert!(served.keeps(&app("asana"), SourceKind::Composio));
    assert!(served.keeps(&app("asana"), SourceKind::Nango));
}

/// A source never skips its own apps because it is listed among those above
/// another: Nango's own read sees only Macro's and the connector's.
#[tokio::test]
async fn nango_sees_only_the_sources_above_it() {
    let served = Above::new()
        .with(SourceKind::ConnectV2, apps(&["linear"]))
        .read()
        .await;

    assert!(served.keeps(&app("hubspot"), SourceKind::Nango));
    assert!(!served.keeps(&app("linear"), SourceKind::Nango));
}

/// A vendor slug is named by the source's alias table first, then as
/// Macro's id with `-` as `_`, then by the one Macro id that squashes alike;
/// an unknown slug is its own app, and a slug that can't be an id is none.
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
    for (vendor, macro_id) in crate::composio::models::TOOLKIT_APPS
        .iter()
        .chain(crate::nango::models::PROVIDER_APPS)
    {
        assert!(
            ids.ids.contains(&app(macro_id)),
            "{vendor}'s alias {macro_id} is not a shipped app id"
        );
    }
}
