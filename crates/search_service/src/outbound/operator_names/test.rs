use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use readonly_pool::ReadOnlyPool;
use sqlx::PgPool;
use uuid::Uuid;

use super::OperatorNamesPgSource;
use crate::domain::operator_names::{
    OperatorNameSource, OperatorNamesService, OwnOrganizers, TypedNames,
};

fn viewer() -> MacroUserId<Lowercase<'static>> {
    MacroUserId::parse_from_str("macro|viewer@example.com")
        .unwrap()
        .lowercase()
}

/// A directory whose names name nobody: these tests read Postgres names.
struct NoPeople;

#[async_trait::async_trait]
impl crate::SearchPeopleNames for NoPeople {
    async fn people_named(
        &self,
        _: macro_user_id::user_id::MacroUserIdStr<'_>,
        _: &str,
        _: usize,
    ) -> Result<Vec<String>, rootcause::Report> {
        Ok(Vec::new())
    }
}

#[async_trait::async_trait]
impl crate::SearchAgentNames for NoPeople {
    async fn agents(
        &self,
        _: macro_user_id::user_id::MacroUserIdStr<'_>,
    ) -> Result<Vec<crate::NamedAgent>, rootcause::Report> {
        Ok(Vec::new())
    }
}

/// The calendar's answer for whose events the viewer made: their inbox and a
/// group calendar it writes, as `calendar_events` reads them.
struct ViewerOrganizes;

impl calendar_events::domain::ports::CalendarEventLabelReader for ViewerOrganizes {
    fn event_labels<'a>(
        &'a self,
        _: &'a str,
        _: &'a [Uuid],
    ) -> futures::future::BoxFuture<
        'a,
        Result<
            std::collections::HashMap<Uuid, calendar_events::domain::labels::EventLabels>,
            rootcause::Report,
        >,
    > {
        Box::pin(async { Ok(std::collections::HashMap::new()) })
    }

    fn own_organizers<'a>(
        &'a self,
        requester_id: &'a str,
    ) -> futures::future::BoxFuture<
        'a,
        Result<calendar_events::domain::models::OwnOrganizers, rootcause::Report>,
    > {
        Box::pin(async move {
            Ok(if requester_id == viewer().as_ref() {
                calendar_events::domain::models::OwnOrganizers {
                    addresses: vec!["Viewer@Example.com".to_string()],
                    group_calendars: vec!["team123@group.calendar.example.com".to_string()],
                }
            } else {
                calendar_events::domain::models::OwnOrganizers::default()
            })
        })
    }
}

fn source(pool: PgPool) -> OperatorNamesPgSource {
    OperatorNamesPgSource {
        db: ReadOnlyPool(pool),
        people: std::sync::Arc::new(NoPeople),
        agents: std::sync::Arc::new(NoPeople),
        calendar: std::sync::Arc::new(ViewerOrganizes),
    }
}

fn ids(ids: &[&str]) -> Vec<Uuid> {
    ids.iter().map(|id| id.parse().unwrap()).collect()
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("operator_names"))
)]
async fn a_channel_name_reaches_the_named_channels_the_viewer_is_in(pool: PgPool) {
    let mut found = source(pool)
        .channels_named(&viewer(), "LAUNCH", 20)
        .await
        .unwrap();
    found.sort();

    assert_eq!(
        found,
        ids(&[
            "d4000000-0000-0000-0000-000000000001",
            "d4000000-0000-0000-0000-000000000003",
        ]),
        "the whole name in either case, not Launch plan, Ana's Launch or the Launch the viewer left"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("operator_names"))
)]
async fn a_channel_name_is_the_whole_name_the_viewer_sees(pool: PgPool) {
    let mut found = source(pool)
        .channels_named(&viewer(), "ana lima", 20)
        .await
        .unwrap();
    found.sort();

    assert_eq!(
        found,
        ids(&[
            "d4000000-0000-0000-0000-000000000005",
            "d4000000-0000-0000-0000-000000000008",
        ]),
        "the DM with Ana and the group named after her alone, not the group of Ana and Ben"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("operator_names"))
)]
async fn a_channel_name_is_typed_with_its_quotes_left_out(pool: PgPool) {
    let found = source(pool)
        .channels_named(&viewer(), "launch beta", 20)
        .await
        .unwrap();

    assert_eq!(
        found,
        ids(&["d4000000-0000-0000-0000-000000000009"]),
        "a term drops the quotes Launch \"beta\" is named with"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("operator_names"))
)]
async fn a_name_longer_than_any_channel_names_none(pool: PgPool) {
    let found = source(pool)
        .channels_named(&viewer(), &"launch".repeat(400), 20)
        .await
        .unwrap();

    assert!(found.is_empty(), "{found:?}");
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("operator_names"))
)]
async fn a_channel_name_is_matched_literally(pool: PgPool) {
    let found = source(pool)
        .channels_named(&viewer(), "launch.*", 20)
        .await
        .unwrap();

    assert!(
        found.is_empty(),
        "regex syntax in a name is escaped: {found:?}"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../fixtures", scripts("operator_names"))
)]
async fn names_resolve_to_the_viewers_own_tags_and_inboxes(pool: PgPool) {
    let service = OperatorNamesService(source(pool));
    let names = TypedNames {
        tags: vec!["finance".to_string()],
        inboxes: vec![
            "viewer@example.com".to_string(),
            "ana@example.com".to_string(),
        ],
        channels: Vec::new(),
        people: Vec::new(),
        agents: Vec::new(),
        own_organizers: true,
    };

    let named = service.resolve(&viewer(), &names).await.unwrap();

    assert_eq!(
        named.tag("Finance"),
        ids(&["d3000000-0000-0000-0000-000000000001"]),
        "the whole label, from the viewer's own tag set only"
    );
    assert_eq!(
        named.inbox("viewer@example.com"),
        ids(&["d1000000-0000-0000-0000-000000000001"])
    );
    assert!(
        named.inbox("ana@example.com").is_empty(),
        "an inbox the viewer doesn't read"
    );
    assert_eq!(
        named.own_organizers(),
        &OwnOrganizers {
            addresses: vec!["viewer@example.com".to_string()],
            group_calendars: vec!["team123@group.calendar.example.com".to_string()],
        },
        "the calendar's organizers for the viewer, in lower case"
    );
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(
        path = "../../../fixtures",
        scripts("operator_names", "operator_names_crowded")
    )
)]
async fn a_channel_name_reaches_past_newer_groups_named_otherwise(pool: PgPool) {
    let found = source(pool)
        .channels_named(&viewer(), "ana lima", 20)
        .await
        .unwrap();

    assert!(
        found.contains(&"d5000000-0000-0000-0000-0000000000ff".parse().unwrap()),
        "25 newer groups of Ana and someone else fill the first page: {found:?}"
    );
}
