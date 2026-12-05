use super::*;
use chrono::{NaiveDate, NaiveTime, TimeZone};
use chrono_tz::Tz;
use item_filters::ast::properties::{
    DateRange, PropertiesLiteral, PropertyEntityType, PropertyMatchValue,
};
use soup_core::models::sort::filter_whole_days_in;

const LOS_ANGELES: Tz = chrono_tz::America::Los_Angeles;
const BERLIN: Tz = chrono_tz::Europe::Berlin;
const AUCKLAND: Tz = chrono_tz::Pacific::Auckland;
const UTC: Tz = chrono_tz::UTC;

fn day(text: &str) -> NaiveDate {
    text.parse().expect("test dates are ISO dates")
}

/// The stored form of a date without a time: 00:00 UTC of the day.
fn whole_day(text: &str) -> Value {
    json!({"type": "Date", "value": format!("{text}T00:00:00Z")})
}

fn timed(at: &str) -> Value {
    json!({"type": "Date", "value": at, "has_time": true})
}

fn untimed_instant(at: &str) -> Value {
    json!({"type": "Date", "value": at})
}

fn midnight(zone: Tz, day: NaiveDate) -> DateTime<Utc> {
    zone.from_local_datetime(&day.and_time(NaiveTime::MIN))
        .single()
        .expect("no zone under test skips midnight")
        .with_timezone(&Utc)
}

/// The viewer's calendar day, as the web asks for it: local midnight to the
/// next local midnight.
fn local_day(zone: Tz, day: NaiveDate) -> DateRange {
    DateRange {
        start: Some(midnight(zone, day)),
        end: Some(midnight(zone, day.succ_opt().expect("not the last day"))),
        whole_days_in: None,
    }
}

async fn seed_dates(pool: &PgPool, values: &[(Uuid, Value)]) -> anyhow::Result<Uuid> {
    let property_id = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO property_definitions (id, user_id, display_name, data_type, is_multi_select)
           SELECT $1, owner, $2, 'DATE', false FROM "Document" WHERE id = $3"#,
        property_id,
        format!("Due {property_id}"),
        A.to_string(),
    )
    .execute(pool)
    .await?;
    for (id, value) in values {
        sqlx::query!(
            "INSERT INTO entity_properties (id, entity_id, entity_type, property_definition_id, values) VALUES ($1, $2, 'DOCUMENT', $3, $4)",
            Uuid::now_v7(),
            id.to_string(),
            property_id,
            value,
        )
        .execute(pool)
        .await?;
    }
    Ok(property_id)
}

/// Documents whose date falls in `range`, read through the same stamping the
/// GraphQL input applies.
async fn matching(
    pool: &PgPool,
    property_id: Uuid,
    range: DateRange,
    zone: Option<Tz>,
) -> anyhow::Result<Vec<Uuid>> {
    let mut filter = documents();
    filter.properties_filter = Some(Arc::new(Expr::val(PropertiesLiteral {
        property_definition_id: property_id,
        entity_type: Some(PropertyEntityType::Document),
        value: PropertyMatchValue::DateRange(range),
    })));
    let query = DynamicSort::read_whole_days_in(
        Query::Sort(DynamicSort::Timestamp(SimpleSortMethod::UpdatedAt), filter),
        zone,
    );
    let mut ids = flat(pool, query, 10)
        .await?
        .into_iter()
        .map(|hydration| hydration.item.id())
        .collect::<Vec<_>>();
    ids.sort();
    Ok(ids)
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_whole_day_matches_its_own_day_in_every_zone(pool: PgPool) -> anyhow::Result<()> {
    for (zone, date) in [
        (LOS_ANGELES, "2026-11-24"),
        (BERLIN, "2026-11-24"),
        (AUCKLAND, "2026-11-24"),
        (UTC, "2026-11-24"),
        // Daylight saving ends or begins on these days, so the local day is
        // 25 or 23 hours long.
        (LOS_ANGELES, "2026-11-01"),
        (BERLIN, "2026-10-25"),
        (AUCKLAND, "2026-09-27"),
    ] {
        let date = day(date);
        let before = date.pred_opt().expect("not the first day");
        let after = date.succ_opt().expect("not the last day");
        let property_id = seed_dates(
            &pool,
            &[
                (A, whole_day(&date.to_string())),
                (B, whole_day(&before.to_string())),
                (C, whole_day(&after.to_string())),
            ],
        )
        .await?;
        assert_eq!(
            matching(&pool, property_id, local_day(zone, date), Some(zone)).await?,
            [A],
            "{zone} {date}"
        );
    }
    Ok(())
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn only_whole_days_move_and_only_with_a_zone(pool: PgPool) -> anyhow::Result<()> {
    let property_id = seed_dates(
        &pool,
        &[
            (A, whole_day("2026-11-24")),
            // 20:00 on Nov 23 in Los Angeles.
            (B, timed("2026-11-24T04:00:00Z")),
            // Local midnight of Nov 24 in Los Angeles, as dates were written
            // there before; it keeps its instant.
            (C, untimed_instant("2026-11-24T08:00:00Z")),
            // A time picked at exactly 00:00 UTC is a time, not a day.
            (D, timed("2026-11-25T00:00:00Z")),
        ],
    )
    .await?;
    let nov_24 = day("2026-11-24");
    for (zone, expected) in [
        (Some(LOS_ANGELES), vec![A, C, D]),
        (Some(BERLIN), vec![A, B, C]),
        (Some(AUCKLAND), vec![A, B, C]),
        (Some(UTC), vec![A, B, C]),
        // Without a zone every value keeps its instant, as before: the whole
        // day reads as the afternoon of Nov 23 in Los Angeles.
        (None, vec![C, D]),
    ] {
        let viewer = zone.unwrap_or(LOS_ANGELES);
        let mut expected = expected;
        expected.sort();
        assert_eq!(
            matching(&pool, property_id, local_day(viewer, nov_24), zone).await?,
            expected,
            "{zone:?}"
        );
    }
    Ok(())
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_whole_day_sorts_after_earlier_times_of_the_day_before(
    pool: PgPool,
) -> anyhow::Result<()> {
    let property_id = seed_dates(
        &pool,
        &[
            (A, whole_day("2026-11-24")),
            // 20:00 on Nov 23 in Los Angeles.
            (B, timed("2026-11-24T04:00:00Z")),
            // 06:00 on Nov 24 in Los Angeles.
            (C, timed("2026-11-24T14:00:00Z")),
        ],
    )
    .await?;
    for (zone, expected) in [
        (Some(LOS_ANGELES), [B, A, C, UNSET, D]),
        (Some(BERLIN), [A, B, C, UNSET, D]),
        (None, [A, B, C, UNSET, D]),
    ] {
        let selected_sort = sort(property_id, SoupSortDirection::Asc).with_whole_days_in(zone);
        let mut cursor =
            DynamicSort::read_whole_days_in(Query::Sort(selected_sort, documents()), zone);
        let mut seen = Vec::new();
        for _ in 0..expected.len() {
            let page = flat(&pool, cursor, 1).await?;
            let Some(last) = page.last() else { break };
            seen.push(last.item.id());
            cursor = continuation(
                last.item.id(),
                last.sort_key,
                SoupItem::sort_on(SimpleSortMethod::UpdatedAt)(&last.item).last_val,
                selected_sort,
            );
        }
        assert_eq!(seen, expected, "{zone:?}");
    }
    Ok(())
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_whole_day_groups_into_its_own_day(pool: PgPool) -> anyhow::Result<()> {
    let property_id = seed_dates(
        &pool,
        &[
            (A, whole_day("2026-11-24")),
            // 20:00 on Nov 23 in Los Angeles.
            (B, timed("2026-11-24T04:00:00Z")),
        ],
    )
    .await?;
    let nov_24 = day("2026-11-24");
    let window = local_day(LOS_ANGELES, nov_24);
    let field = GroupByField::Property {
        property_definition_id: property_id,
        entity_type: Some("DOCUMENT".into()),
        bucketing: Some(PropertyBucketing::DateRanges(PropertyDateRanges {
            ranges: vec![
                PropertyDateRange {
                    key: "earlier".into(),
                    start: None,
                    end: window.start,
                },
                PropertyDateRange {
                    key: "nov 24".into(),
                    start: window.start,
                    end: window.end,
                },
                PropertyDateRange {
                    key: "later".into(),
                    start: window.end,
                    end: None,
                },
            ],
            missing_value_bucket_key: "missing".into(),
            whole_days_in: None,
        })),
    };
    for (zone, expected) in [
        (Some(LOS_ANGELES), [("earlier", B), ("nov 24", A)]),
        (None, [("earlier", A), ("earlier", B)]),
    ] {
        let selected_sort = sort(property_id, SoupSortDirection::Asc);
        let request = soup_core::models::GroupedSortRequest::initial(
            MacroUserIdStr::parse_from_str("macro|viewer@example.com")?,
            10,
            selected_sort,
            documents(),
            GroupingConfig {
                field: field.clone(),
                group_key: None,
                per_group_limit: None,
            },
        )
        .read_whole_days_in(zone);
        let mut dated = grouped(&pool, request.cursor, request.grouping.field, None, 10)
            .await?
            .into_iter()
            .filter(|item| item.key != "missing")
            .map(|item| (item.key, item.item.id()))
            .collect::<Vec<_>>();
        dated.sort();
        assert_eq!(
            dated,
            expected.map(|(key, id)| (key.to_owned(), id)),
            "{zone:?}"
        );
    }
    Ok(())
}

#[test]
fn every_zone_reaches_the_filter() {
    for zone in chrono_tz::TZ_VARIANTS {
        let filter = filter_whole_days_in(
            EntityFilterAst {
                properties_filter: Some(Arc::new(Expr::val(PropertiesLiteral {
                    property_definition_id: UNSET,
                    entity_type: None,
                    value: PropertyMatchValue::DateRange(local_day(UTC, day("2026-11-24"))),
                }))),
                ..EntityFilterAst::mock_empty()
            },
            Some(zone),
        );
        let Some(Expr::Literal(PropertiesLiteral {
            value: PropertyMatchValue::DateRange(range),
            ..
        })) = filter.properties_filter.as_deref()
        else {
            panic!("the literal stays a date range");
        };
        assert_eq!(
            range.whole_days_in.as_ref().map(|name| name.as_str()),
            Some(zone.name())
        );
    }
}

#[test]
fn without_a_zone_the_date_expression_is_unchanged() {
    assert_eq!(
        crate::pg_soup_repo::grouping::property_date_expression("ep", None),
        "CASE WHEN ep.values->>'type' = 'Date' THEN (ep.values->>'value')::timestamptz END"
    );
}

#[sqlx::test(
    fixtures(
        path = "../../../../../../../../../../macro_db/macro_db_client/fixtures",
        scripts("mixed_items_expanded")
    ),
    migrator = "MACRO_DB_MIGRATIONS"
)]
async fn a_zone_reads_open_and_inverted_ranges_like_the_plain_filter(
    pool: PgPool,
) -> anyhow::Result<()> {
    let property_id = seed_dates(
        &pool,
        &[
            (A, whole_day("2026-11-23")),
            (B, whole_day("2026-11-24")),
            (C, whole_day("2026-11-25")),
            (D, json!({"type": "String", "value": "2026-11-24"})),
        ],
    )
    .await?;
    let nov_24 = midnight(LOS_ANGELES, day("2026-11-24"));
    let nov_25 = midnight(LOS_ANGELES, day("2026-11-25"));
    for (range, expected) in [
        // Overdue: before the viewer's today.
        ((None, Some(nov_24)), vec![A]),
        // From today on.
        ((Some(nov_24), None), vec![B, C]),
        // Any date at all.
        ((None, None), vec![A, B, C]),
        // An empty day and an inverted range match nothing.
        ((Some(nov_24), Some(nov_24)), vec![]),
        ((Some(nov_25), Some(nov_24)), vec![]),
    ] {
        let (start, end) = range;
        let mut expected = expected;
        expected.sort();
        let range = DateRange {
            start,
            end,
            whole_days_in: None,
        };
        assert_eq!(
            matching(&pool, property_id, range, Some(LOS_ANGELES)).await?,
            expected,
            "{start:?}..{end:?}"
        );
    }
    Ok(())
}
