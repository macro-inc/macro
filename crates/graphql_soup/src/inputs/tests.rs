use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};
use models_pagination::{CursorVal, Query};

use super::date_ranges::{GraphqlDateBucketRange, GraphqlPropertyBucketingType};
use super::*;

fn test_macro_user_id() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|user@example.com")
        .unwrap()
        .into_owned()
}

#[test]
fn maps_email_view_to_soup_request() {
    let request = SoupInput::Initial(Box::new(SoupInitialInput {
        sort_property_definition_id: None,
        limit: None,
        expand: None,
        sort_method: None,
        email_view: Some(GraphqlEmailView::Sent),
        filters: None,
        sort_direction: None,
        channel_reads: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id(), vec![])
    .unwrap();

    assert_eq!(request.email_preview_view.to_string(), "sent");
}

#[test]
fn defaults_email_view_to_inbox() {
    let request = SoupInput::Initial(Box::new(SoupInitialInput {
        sort_property_definition_id: None,
        limit: None,
        expand: None,
        sort_method: None,
        email_view: None,
        filters: None,
        sort_direction: None,
        channel_reads: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id(), vec![])
    .unwrap();

    assert_eq!(request.email_preview_view.to_string(), "inbox");
}

#[test]
fn maps_soup_cursor_continuation() {
    let cursor = Base64Str::encode_json(CursorWithValAndFilter {
        id: uuid::Uuid::from_u128(1),
        limit: 25,
        val: CursorVal {
            sort_type: SimpleSortMethod::UpdatedAt,
            last_val: chrono::DateTime::default(),
        },
        filter: item_filters::ast::EntityFilterAst::default(),
    });
    let request = SoupInput::Continuation(SoupContinuationInput {
        cursor: cursor.to_string(),
        expand: Some(false),
        email_view: Some(GraphqlEmailView::Sent),
        sort_direction: None,
        channel_reads: None,
        time_zone: None,
    })
    .into_request(test_macro_user_id(), vec![])
    .unwrap();

    assert_eq!(request.limit, 25);
    assert!(matches!(request.cursor, SoupQuery::Simple(_)));
    assert_eq!(request.email_preview_view.to_string(), "sent");
    assert!(matches!(request.soup_type, SoupType::UnExpanded));
}

#[test]
fn maps_notified_at_to_notified_soup_request() {
    let request = SoupInput::Initial(Box::new(SoupInitialInput {
        sort_property_definition_id: None,
        limit: Some(500),
        expand: None,
        sort_method: Some(GraphqlSimpleSortMethod::NotifiedAt),
        email_view: None,
        filters: None,
        sort_direction: None,
        channel_reads: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id(), vec![])
    .unwrap();

    assert_eq!(request.limit, 500);
    assert!(matches!(request.cursor, SoupQuery::Notified(_)));
}

#[test]
fn continues_a_notified_cursor_as_a_notified_request() {
    let cursor = Base64Str::encode_json(CursorWithValAndFilter {
        id: "00000000-0000-0000-0000-000000000001".to_owned(),
        limit: 500,
        val: CursorVal {
            sort_type: NotifiedAt,
            last_val: chrono::DateTime::default(),
        },
        filter: item_filters::ast::EntityFilterAst::default(),
    });
    let request = SoupInput::Continuation(SoupContinuationInput {
        cursor: cursor.to_string(),
        expand: None,
        email_view: None,
        sort_direction: None,
        channel_reads: None,
        time_zone: None,
    })
    .into_request(test_macro_user_id(), vec![])
    .unwrap();

    assert_eq!(request.limit, 500);
    assert!(matches!(request.cursor, SoupQuery::Notified(_)));
}

#[test]
fn rejects_ascending_notified_at() {
    let result = SoupInput::Initial(Box::new(SoupInitialInput {
        sort_property_definition_id: None,
        limit: None,
        expand: None,
        sort_method: Some(GraphqlSimpleSortMethod::NotifiedAt),
        email_view: None,
        filters: None,
        sort_direction: Some(GraphqlSortDirection::Asc),
        channel_reads: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id(), vec![]);

    assert!(result.is_err());
}

#[test]
fn rejects_grouped_notified_at() {
    let result = GroupedSoupInput::Initial(Box::new(GroupedSoupInitialInput {
        sort_property_definition_id: None,
        sort_direction: None,
        group_by: GraphqlGroupByInput {
            field: GraphqlGroupByField::EntityType,
            property_definition_id: None,
            entity_type: None,
            bucketing: None,
        },
        limit: None,
        sort_method: Some(GraphqlSimpleSortMethod::NotifiedAt),
        filters: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id());

    assert!(result.is_err());
}

#[test]
fn maps_touched_by_me_to_touched_soup_request() {
    let request = SoupInput::Initial(Box::new(SoupInitialInput {
        sort_property_definition_id: None,
        limit: Some(50),
        expand: None,
        sort_method: Some(GraphqlSimpleSortMethod::TouchedByMe),
        email_view: None,
        filters: None,
        sort_direction: None,
        channel_reads: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id(), vec![])
    .unwrap();

    assert_eq!(request.limit, 50);
    assert!(matches!(request.cursor, SoupQuery::Touched(_)));
}

/// The cursor shape the touched feed emits: a string entity id and the
/// touched sort marker.
fn touched_cursor() -> String {
    Base64Str::encode_json(CursorWithValAndFilter {
        id: "00000000-0000-0000-0000-000000000001".to_owned(),
        limit: 50,
        val: CursorVal {
            sort_type: TouchedByMe,
            last_val: chrono::DateTime::default(),
        },
        filter: item_filters::ast::EntityFilterAst::default(),
    })
    .to_string()
}

#[test]
fn continues_a_touched_cursor_as_a_touched_request() {
    let request = SoupInput::Continuation(SoupContinuationInput {
        cursor: touched_cursor(),
        expand: None,
        email_view: None,
        sort_direction: None,
        channel_reads: None,
        time_zone: None,
    })
    .into_request(test_macro_user_id(), vec![])
    .unwrap();

    assert_eq!(request.limit, 50);
    assert!(matches!(request.cursor, SoupQuery::Touched(_)));
}

#[test]
fn rejects_ascending_touched_by_me_initial_and_continued() {
    let initial = SoupInput::Initial(Box::new(SoupInitialInput {
        sort_property_definition_id: None,
        limit: None,
        expand: None,
        sort_method: Some(GraphqlSimpleSortMethod::TouchedByMe),
        email_view: None,
        filters: None,
        sort_direction: Some(GraphqlSortDirection::Asc),
        channel_reads: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id(), vec![]);
    let continued = SoupInput::Continuation(SoupContinuationInput {
        cursor: touched_cursor(),
        expand: None,
        email_view: None,
        sort_direction: Some(GraphqlSortDirection::Asc),
        channel_reads: None,
        time_zone: None,
    })
    .into_request(test_macro_user_id(), vec![]);

    assert!(initial.is_err());
    assert!(continued.is_err());
}

#[test]
fn rejects_grouped_touched_by_me() {
    let result = GroupedSoupInput::Initial(Box::new(GroupedSoupInitialInput {
        sort_property_definition_id: None,
        sort_direction: None,
        group_by: GraphqlGroupByInput {
            field: GraphqlGroupByField::EntityType,
            property_definition_id: None,
            entity_type: None,
            bucketing: None,
        },
        limit: None,
        sort_method: Some(GraphqlSimpleSortMethod::TouchedByMe),
        filters: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id());

    assert!(result.is_err());
}

#[test]
fn maps_initial_grouped_input() {
    let request = GroupedSoupInput::Initial(Box::new(GroupedSoupInitialInput {
        sort_property_definition_id: None,
        sort_direction: None,
        group_by: GraphqlGroupByInput {
            field: GraphqlGroupByField::EntityType,
            property_definition_id: None,
            entity_type: None,
            bucketing: None,
        },
        limit: Some(42),
        sort_method: Some(GraphqlSimpleSortMethod::UpdatedAt),
        filters: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id())
    .unwrap();

    assert_eq!(request.limit, 42);
    assert!(request.grouping.group_key.is_none());
    assert!(matches!(
        request.cursor,
        Query::Sort(DynamicSort::Timestamp(SimpleSortMethod::UpdatedAt), _)
    ));
}

#[test]
fn maps_grouped_cursor_continuation() {
    let cursor = Base64Str::encode_json(CursorWithValAndFilter {
        id: uuid::Uuid::from_u128(1),
        limit: 25,
        val: CursorVal {
            sort_type: SimpleSortMethod::UpdatedAt,
            last_val: chrono::DateTime::default(),
        },
        filter: item_filters::ast::EntityFilterAst::default(),
    });
    let request = GroupedSoupInput::Continuation(GroupedSoupContinuationInput {
        group_by: GraphqlGroupByInput {
            field: GraphqlGroupByField::EntityType,
            property_definition_id: None,
            entity_type: None,
            bucketing: None,
        },
        group_key: "document".to_owned(),
        cursor: cursor.to_string(),
        time_zone: None,
    })
    .into_request(test_macro_user_id())
    .unwrap();

    assert_eq!(request.limit, 25);
    assert_eq!(request.grouping.group_key.as_deref(), Some("document"));
    assert!(matches!(request.cursor, Query::Cursor(_)));
}

fn date_range_input() -> GraphqlGroupByInput {
    GraphqlGroupByInput {
        field: GraphqlGroupByField::Property,
        property_definition_id: Some(ID::from("00000000-0000-0000-0000-000000000012")),
        entity_type: Some(GraphqlPropertyEntityType::Document),
        bucketing: Some(GraphqlPropertyBucketing {
            kind: GraphqlPropertyBucketingType::DateRanges,
            ranges: vec![
                GraphqlDateBucketRange {
                    key: "before-review".to_owned(),
                    start: None,
                    end: Some("2026-03-08T05:00:00Z".to_owned()),
                },
                GraphqlDateBucketRange {
                    key: "review-window".to_owned(),
                    start: Some("2026-03-08T05:00:00Z".to_owned()),
                    end: Some("2026-03-09T04:00:00Z".to_owned()),
                },
                GraphqlDateBucketRange {
                    key: "after-review".to_owned(),
                    start: Some("2026-03-09T04:00:00Z".to_owned()),
                    end: None,
                },
            ],
            missing_value_bucket_key: "no-review-date".to_owned(),
        }),
    }
}

#[test]
fn date_ranges_require_a_selected_property() {
    for field in [
        GraphqlGroupByField::Date,
        GraphqlGroupByField::EntityType,
        GraphqlGroupByField::Project,
    ] {
        let mut input = date_range_input();
        input.field = field;
        input.property_definition_id = None;
        input.entity_type = None;
        assert!(input.into_group_by_field().is_err());
    }

    let mut input = date_range_input();
    input.property_definition_id = None;
    assert!(input.into_group_by_field().is_err());
}

#[test]
fn invalid_date_range_timestamps_are_rejected() {
    let mut input = date_range_input();
    input.bucketing.as_mut().unwrap().ranges[0].end = Some("not-a-timestamp".to_owned());
    assert!(input.into_group_by_field().is_err());
}

#[test]
fn invalid_date_buckets_are_rejected_during_input_conversion() {
    let mut empty = date_range_input();
    empty.bucketing.as_mut().unwrap().ranges.clear();
    assert!(empty.into_group_by_field().is_err());

    let mut overlapping = date_range_input();
    overlapping.bucketing.as_mut().unwrap().ranges[1].start =
        Some("2026-03-07T05:00:00Z".to_owned());
    assert!(overlapping.into_group_by_field().is_err());

    let mut duplicate_key = date_range_input();
    duplicate_key
        .bucketing
        .as_mut()
        .unwrap()
        .missing_value_bucket_key = "before-review".to_owned();
    assert!(duplicate_key.into_group_by_field().is_err());
}

#[test]
fn date_range_grouping_preserves_custom_keys_and_timestamp_sorting() {
    let request = GroupedSoupInput::Initial(Box::new(GroupedSoupInitialInput {
        sort_property_definition_id: None,
        sort_direction: None,
        group_by: date_range_input(),
        limit: Some(25),
        sort_method: Some(GraphqlSimpleSortMethod::UpdatedAt),
        filters: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id())
    .unwrap();
    assert_eq!(request.limit, 25);
    let (property, ranges) = request.grouping.field.date_ranges().unwrap();
    assert_eq!(property, Uuid::from_u128(18));
    assert_eq!(ranges.missing_value_bucket_key, "no-review-date");
    assert_eq!(ranges.ranges[1].key, "review-window");
    assert_eq!(
        ranges.ranges[1].end.unwrap() - ranges.ranges[1].start.unwrap(),
        chrono::Duration::hours(23)
    );
}

#[test]
fn property_sort_keeps_null_position_without_a_query_context() {
    let definition = Uuid::from_u128(18);
    let request = SoupInput::Initial(Box::new(SoupInitialInput {
        limit: Some(10),
        expand: Some(false),
        sort_method: Some(GraphqlSimpleSortMethod::Property),
        sort_property_definition_id: Some(ID::from(definition.to_string())),
        email_view: None,
        filters: None,
        sort_direction: Some(GraphqlSortDirection::Asc),
        channel_reads: None,
        time_zone: None,
    }))
    .into_request(test_macro_user_id(), vec![])
    .unwrap();
    let SoupQuery::Property(query) = request.cursor else {
        panic!("expected property sort")
    };
    let sort = *query.sort_method();
    let cursor = Base64Str::encode_json(CursorWithValAndFilter {
        id: Uuid::from_u128(1),
        limit: 10,
        val: models_pagination::CursorVal {
            sort_type: sort,
            last_val: sort.position(None, None, chrono::DateTime::default()),
        },
        filter: EntityFilterAst::default(),
    })
    .type_erase();
    let continued = SoupInput::Continuation(SoupContinuationInput {
        cursor,
        expand: None,
        email_view: None,
        sort_direction: None,
        channel_reads: None,
        time_zone: None,
    })
    .into_request(test_macro_user_id(), vec![])
    .unwrap();
    let SoupQuery::Property(query) = continued.cursor else {
        panic!("expected property cursor")
    };
    assert!(
        matches!(query.sort_method(), DynamicSort::Property { property_definition_id, direction: SoupSortDirection::Asc, whole_days_in: None } if *property_definition_id == definition)
    );
    assert_eq!(query.vals().1.unwrap().key(), None);
}

#[test]
fn channel_reads_default_to_the_replica_and_follow_each_page() {
    let initial = |channel_reads| {
        SoupInput::Initial(Box::new(SoupInitialInput {
            sort_property_definition_id: None,
            limit: None,
            expand: None,
            sort_method: None,
            email_view: None,
            filters: None,
            sort_direction: None,
            channel_reads,
            time_zone: None,
        }))
    };
    let continuation = |channel_reads| {
        SoupInput::Continuation(SoupContinuationInput {
            cursor: "cursor".to_string(),
            expand: None,
            email_view: None,
            sort_direction: None,
            channel_reads,
            time_zone: None,
        })
    };

    assert_eq!(initial(None).channel_reads(), SoupChannelReads::Replica);
    assert_eq!(
        initial(Some(SoupChannelReads::Primary)).channel_reads(),
        SoupChannelReads::Primary
    );
    assert_eq!(
        continuation(None).channel_reads(),
        SoupChannelReads::Replica
    );
    assert_eq!(
        continuation(Some(SoupChannelReads::Primary)).channel_reads(),
        SoupChannelReads::Primary
    );
}

#[test]
fn maps_spam_and_trash_email_views_to_their_folders() {
    for (view, expected) in [
        (GraphqlEmailView::Spam, "spam"),
        (GraphqlEmailView::Trash, "trash"),
    ] {
        let request = SoupInput::Continuation(SoupContinuationInput {
            cursor: Base64Str::encode_json(CursorWithValAndFilter {
                id: uuid::Uuid::from_u128(1),
                limit: 25,
                val: CursorVal {
                    sort_type: SimpleSortMethod::UpdatedAt,
                    last_val: chrono::DateTime::default(),
                },
                filter: item_filters::ast::EntityFilterAst::default(),
            })
            .to_string(),
            expand: None,
            email_view: Some(view),
            sort_direction: None,
            channel_reads: None,
            time_zone: None,
        })
        .into_request(test_macro_user_id(), vec![])
        .unwrap();

        assert_eq!(request.email_preview_view.to_string(), expected);
    }
}

fn due_date_cursor(sort_zone: Option<chrono_tz::Tz>, filter_zone: &str) -> String {
    use item_filters::ast::properties::{
        DateRange, PropertiesLiteral, PropertyMatchValue, WholeDayZone,
    };
    let sort = DynamicSort::Property {
        property_definition_id: Uuid::from_u128(18),
        direction: SoupSortDirection::Asc,
        whole_days_in: sort_zone,
    };
    Base64Str::encode_json(CursorWithValAndFilter {
        id: Uuid::from_u128(1),
        limit: 10,
        val: models_pagination::CursorVal {
            sort_type: sort,
            last_val: sort.position(None, None, chrono::DateTime::default()),
        },
        filter: EntityFilterAst {
            properties_filter: Some(std::sync::Arc::new(filter_ast::Expr::val(
                PropertiesLiteral {
                    property_definition_id: Uuid::from_u128(18),
                    entity_type: None,
                    value: PropertyMatchValue::DateRange(DateRange {
                        start: None,
                        end: None,
                        whole_days_in: Some(WholeDayZone::new(filter_zone).unwrap()),
                    }),
                },
            ))),
            ..EntityFilterAst::default()
        },
    })
    .type_erase()
}

fn zones_read(
    query: &Query<Uuid, DynamicSort, EntityFilterAst>,
) -> (Option<String>, Option<String>) {
    use item_filters::ast::properties::{PropertiesLiteral, PropertyMatchValue};
    let DynamicSort::Property { whole_days_in, .. } = query.sort_method() else {
        panic!("expected a property sort")
    };
    let Some(filter_ast::Expr::Literal(PropertiesLiteral {
        value: PropertyMatchValue::DateRange(range),
        ..
    })) = query.filter().properties_filter.as_deref()
    else {
        panic!("expected a date literal")
    };
    (
        whole_days_in.map(|zone| zone.name().to_owned()),
        range
            .whole_days_in
            .as_ref()
            .map(|zone| zone.as_str().to_owned()),
    )
}

#[test]
fn each_page_reads_whole_days_in_the_zone_it_sends() {
    for (time_zone, expected) in [
        (
            Some("America/Los_Angeles"),
            Some("America/Los_Angeles".to_owned()),
        ),
        // A page without a zone reads by instant, whatever its cursor held.
        (None, None),
    ] {
        let request = SoupInput::Continuation(SoupContinuationInput {
            cursor: due_date_cursor(Some(chrono_tz::Europe::Berlin), "Europe/Berlin"),
            expand: None,
            email_view: None,
            sort_direction: None,
            channel_reads: None,
            time_zone: time_zone.map(str::to_owned),
        })
        .into_request(test_macro_user_id(), vec![])
        .unwrap();
        let SoupQuery::Property(query) = request.cursor else {
            panic!("expected property cursor")
        };
        assert_eq!(zones_read(&query), (expected.clone(), expected));
    }
}

#[test]
fn grouped_pages_read_whole_days_in_the_zone_they_send() {
    let initial = GroupedSoupInput::Initial(Box::new(GroupedSoupInitialInput {
        sort_property_definition_id: Some(ID::from(Uuid::from_u128(18).to_string())),
        sort_direction: Some(GraphqlSortDirection::Asc),
        group_by: date_range_input(),
        limit: Some(25),
        sort_method: Some(GraphqlSimpleSortMethod::Property),
        filters: None,
        time_zone: Some("Pacific/Auckland".to_owned()),
    }))
    .into_request(test_macro_user_id())
    .unwrap();
    let (_, ranges) = initial.grouping.field.date_ranges().unwrap();
    assert_eq!(ranges.whole_days_in, Some(chrono_tz::Pacific::Auckland));
    assert!(matches!(
        initial.cursor.sort_method(),
        DynamicSort::Property {
            whole_days_in: Some(chrono_tz::Pacific::Auckland),
            ..
        }
    ));

    let continued = GroupedSoupInput::Continuation(GroupedSoupContinuationInput {
        group_by: date_range_input(),
        group_key: "review-window".to_owned(),
        cursor: due_date_cursor(None, "UTC"),
        time_zone: Some("Europe/Berlin".to_owned()),
    })
    .into_request(test_macro_user_id())
    .unwrap();
    let (_, ranges) = continued.grouping.field.date_ranges().unwrap();
    assert_eq!(ranges.whole_days_in, Some(chrono_tz::Europe::Berlin));
    let berlin = Some("Europe/Berlin".to_owned());
    assert_eq!(zones_read(&continued.cursor), (berlin.clone(), berlin));
}

#[test]
fn a_time_zone_the_tz_database_does_not_know_is_rejected() {
    for time_zone in ["Mars/Olympus_Mons", "PST8PDT'; --", ""] {
        let result = SoupInput::Initial(Box::new(SoupInitialInput {
            limit: None,
            expand: None,
            sort_method: None,
            sort_property_definition_id: None,
            email_view: None,
            filters: None,
            sort_direction: None,
            channel_reads: None,
            time_zone: Some(time_zone.to_owned()),
        }))
        .into_request(test_macro_user_id(), vec![]);
        assert!(result.is_err(), "{time_zone:?}");
    }
}
