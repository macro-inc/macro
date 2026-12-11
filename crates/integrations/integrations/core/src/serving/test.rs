//! The catalog tables' rules, over neutral sources.

use super::fixture::{self, CatalogFixture};
use super::*;
use crate::test_support::{ALPHA, BETA, GAMMA, app};

/// A refusal the table should answer, by shape.
type Refusal = fn(&CatalogInvalid) -> bool;

/// The table refuses what the database refuses.
#[test]
fn the_table_refuses_rows_that_break_the_rules() {
    let cases: Vec<(&str, CatalogFixture, Refusal)> = vec![
        (
            "two rows on one source",
            CatalogFixture::default()
                .serving("one", ALPHA, "one")
                .deprecating("one", ALPHA, "one-again"),
            |error| matches!(error, CatalogInvalid::DuplicateRow { .. }),
        ),
        (
            "one source app behind two integrations",
            CatalogFixture::default()
                .serving("one", ALPHA, "shared")
                .serving("two", ALPHA, "shared"),
            |error| matches!(error, CatalogInvalid::SharedSourceApp { .. }),
        ),
        (
            "two serving rows",
            CatalogFixture::default().serving("one", ALPHA, "one").row(
                "one",
                BETA,
                "one",
                ServingStatus::Degraded,
            ),
            |error| matches!(error, CatalogInvalid::TwoServing { .. }),
        ),
        (
            "part of itself",
            CatalogFixture::default()
                .serving("one", ALPHA, "one")
                .part_of("one"),
            |error| matches!(error, CatalogInvalid::PartOfItself { .. }),
        ),
        (
            "part of an integration with no row on its source",
            CatalogFixture::default()
                .serving("suite", BETA, "suite")
                .serving("files", ALPHA, "suite/files")
                .part_of("suite"),
            |error| matches!(error, CatalogInvalid::PartOfMissing { .. }),
        ),
    ];
    for (case, fixture, expected) in cases {
        let error = fixture.try_build().expect_err(case);
        assert!(expected(&error), "{case}: {error}");
    }
}

/// One serving row beside any number of rows that serve nothing is fine,
/// and so is a source app shared across sources.
#[test]
fn one_serving_row_beside_retired_ones_is_a_valid_table() {
    let table = CatalogFixture::default()
        .serving("one", ALPHA, "one")
        .deprecating("one", BETA, "one")
        .deprecated("one", GAMMA, "one")
        .serving("suite", ALPHA, "suite")
        .serving("files", ALPHA, "suite/files")
        .part_of("suite")
        .build();

    assert_eq!(table.serving(&app("one")).unwrap().source, ALPHA);
    assert_eq!(table.part_of(&app("files")), Some(&app("suite")));
    assert_eq!(table.part_of(&app("suite")), None);
    assert_eq!(
        table
            .row_of_source_app(BETA, &SourceAppId::parse("one").unwrap())
            .unwrap()
            .integration,
        app("one")
    );
}

/// Where new connections go and what the catalog entry says, by the
/// serving row's and its source's status.
#[test]
fn the_offer_follows_the_serving_row_and_its_source() {
    struct Case {
        name: &'static str,
        row: ServingStatus,
        source: ServingStatus,
        connectable: bool,
        notice: Option<(NoticeKind, Option<&'static str>)>,
    }
    let cases = [
        Case {
            name: "healthy",
            row: ServingStatus::Healthy,
            source: ServingStatus::Healthy,
            connectable: true,
            notice: None,
        },
        Case {
            name: "degraded row: its copy",
            row: ServingStatus::Degraded,
            source: ServingStatus::Healthy,
            connectable: true,
            notice: Some((NoticeKind::Outage, Some("row copy"))),
        },
        Case {
            name: "degraded source: its copy",
            row: ServingStatus::Healthy,
            source: ServingStatus::Degraded,
            connectable: true,
            notice: Some((NoticeKind::Outage, Some("source copy"))),
        },
        Case {
            name: "deprecating source serves nothing",
            row: ServingStatus::Healthy,
            source: ServingStatus::Deprecating,
            connectable: false,
            notice: Some((NoticeKind::Unavailable, Some("row copy"))),
        },
        Case {
            name: "deprecated row serves nothing",
            row: ServingStatus::Deprecated,
            source: ServingStatus::Healthy,
            connectable: false,
            notice: Some((NoticeKind::Unavailable, Some("row copy"))),
        },
    ];
    for case in cases {
        let table = CatalogFixture::default()
            .source(ALPHA, case.source, Some("source copy"))
            .row("one", ALPHA, "one", case.row)
            .copy("row copy")
            .build();
        let offer = table.offer(&app("one"));
        let (connectable, notice) = match offer {
            Offer::Connectable { notice, .. } => (true, notice),
            Offer::NotOffered { notice, .. } => (false, Some(notice)),
            Offer::Unlisted => panic!("{}: unlisted", case.name),
        };
        assert_eq!(connectable, case.connectable, "{}", case.name);
        assert_eq!(
            notice.map(|notice| (notice.kind, notice.message)),
            case.notice
                .map(|(kind, message)| (kind, message.map(str::to_owned))),
            "{}",
            case.name
        );
    }
    assert_eq!(CatalogTable::default().offer(&app("none")), Offer::Unlisted);
}

/// What an existing connection shows, by its row's and its source's
/// status, and whether another source serves the integration.
#[test]
fn notices_follow_the_pair_of_statuses() {
    use NoticeKind::{MustReconnect, Outage, UpgradeAvailable};
    let cases: [(&str, ServingStatus, ServingStatus, bool, &[NoticeKind]); 7] = [
        (
            "healthy",
            ServingStatus::Healthy,
            ServingStatus::Healthy,
            false,
            &[],
        ),
        (
            "degraded source",
            ServingStatus::Healthy,
            ServingStatus::Degraded,
            false,
            &[Outage],
        ),
        (
            "deprecating, served elsewhere",
            ServingStatus::Deprecating,
            ServingStatus::Healthy,
            true,
            &[UpgradeAvailable],
        ),
        (
            "deprecating, served nowhere",
            ServingStatus::Deprecating,
            ServingStatus::Healthy,
            false,
            &[],
        ),
        (
            "deprecating under a degraded source",
            ServingStatus::Deprecating,
            ServingStatus::Degraded,
            true,
            &[Outage, UpgradeAvailable],
        ),
        (
            "deprecated row",
            ServingStatus::Deprecated,
            ServingStatus::Healthy,
            true,
            &[MustReconnect],
        ),
        (
            "deprecated source",
            ServingStatus::Deprecating,
            ServingStatus::Deprecated,
            true,
            &[MustReconnect],
        ),
    ];
    for (case, row_status, source_status, elsewhere, expected) in cases {
        let mut fixture = CatalogFixture::default()
            .source(BETA, source_status, None)
            .row("one", BETA, "one", row_status);
        if elsewhere {
            fixture = fixture.serving("one", ALPHA, "one");
        }
        let table = fixture.build();
        let row = table.row(&app("one"), BETA).unwrap();
        let kinds: Vec<NoticeKind> = table
            .notices(row)
            .into_iter()
            .map(|notice| notice.kind)
            .collect();
        assert_eq!(kinds, expected, "{case}");
    }
}

/// Only an absolute https URL or an inline image is an icon.
#[test]
fn only_https_and_inline_image_urls_are_icons() {
    assert!(Icon::parse("https://icons.example.com/one.png").is_ok());
    assert!(Icon::parse("data:image/svg+xml;base64,PHN2Zy8+").is_ok());
    assert!(Icon::parse("  https://icons.example.com/one.png ").is_ok());
    assert!(Icon::parse("http://icons.example.com/one.png").is_err());
    assert!(Icon::parse("javascript:alert(1)").is_err());
    assert!(Icon::parse("/relative.png").is_err());
    assert!(Icon::parse("https://").is_err());
    assert!(Icon::parse("data:text/html,<b>").is_err());
    assert!(Icon::parse("").is_err());
}

/// What an unconnected app would provide comes from its endpoints and its
/// source's declared API traits.
#[test]
fn an_unconnected_apps_surfaces_come_from_its_endpoints() {
    let api = crate::source::ApiTraits {
        names_account: true,
        downloads: true,
    };
    let only_api = SourceApp::new(
        SourceAppId::parse("one").unwrap(),
        [EndpointName::api()],
        fixture::icon("one"),
    );
    let only_mcp = SourceApp::new(
        SourceAppId::parse("one").unwrap(),
        [EndpointName::mcp()],
        fixture::icon("one"),
    );

    let surfaces = only_api.surfaces(api);
    assert!(surfaces.api() && !surfaces.mcp());
    assert!(surfaces.api_names_account() && surfaces.api_downloads());
    let surfaces = only_mcp.surfaces(api);
    assert!(surfaces.mcp() && !surfaces.api() && !surfaces.api_downloads());
}
