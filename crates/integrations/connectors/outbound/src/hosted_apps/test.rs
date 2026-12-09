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
