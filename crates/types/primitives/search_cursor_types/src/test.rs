use super::*;

/// A cursor minted before CRM search existed (no `crm_company_cursor`
/// field) must still decode, with the new field defaulting to a fresh
/// `NotDone(None)` rather than failing.
#[test]
fn decodes_legacy_cursor_without_crm_field() {
    let legacy = r#"{"document_name_cursor":"Done","chat_name_cursor":"Done","content_cursor":"Done","project_name_cursor":"Done"}"#;
    let encoded = BASE64.encode(legacy);

    let cursor = SearchCursor::decode(&encoded).expect("legacy cursor should decode");

    assert!(
        cursor.crm_company_cursor.has_more(),
        "missing crm cursor should default to NotDone(None)"
    );
    // The four legacy sources are Done, but the defaulted CRM cursor is
    // NotDone, so the whole cursor is not yet exhausted.
    assert!(!cursor.is_exhausted());
}

/// A cursor minted before channels were name-searched in Postgres (no
/// `channel_name_cursor` field) decodes with a fresh channel cursor, so
/// the next page runs the channel search from the start.
#[test]
fn decodes_legacy_cursor_without_channel_name_field() {
    let legacy = r#"{"chat_name_cursor":"Done","content_cursor":"Done","project_name_cursor":"Done","crm_company_cursor":"Done"}"#;
    let encoded = BASE64.encode(legacy);

    let cursor = SearchCursor::decode(&encoded).expect("legacy cursor should decode");

    assert!(cursor.channel_name_cursor.has_more());
    assert!(!cursor.is_exhausted());
}

/// A cursor minted before the matching mode was carried decodes without
/// one, and a cursor without one serializes exactly as it used to.
#[test]
fn legacy_cursor_has_no_term_matching_and_stays_byte_identical() {
    let legacy = r#"{"chat_name_cursor":"Done","content_cursor":{"NotDone":null},"project_name_cursor":"Done","crm_company_cursor":"Done","channel_name_cursor":"Done"}"#;

    let cursor = SearchCursor::decode(&BASE64.encode(legacy)).expect("legacy cursor decodes");

    assert_eq!(cursor.document_term_matching, None);
    assert_eq!(cursor.encode(), Some(BASE64.encode(legacy)));
}

/// A mode from a newer build must not make the whole cursor undecodable:
/// the handler treats an undecodable cursor as no cursor and would serve
/// page one again.
#[test]
fn unknown_term_matching_reads_as_absent_and_keeps_the_position() {
    let newer = r#"{"chat_name_cursor":"Done","content_cursor":{"NotDone":null},"project_name_cursor":"Done","crm_company_cursor":"Done","channel_name_cursor":"Done","document_term_matching":"semantic"}"#;

    let cursor = SearchCursor::decode(&BASE64.encode(newer)).expect("cursor decodes");

    assert_eq!(cursor.document_term_matching, None);
    assert!(cursor.chat_name_cursor.is_done());
    assert!(cursor.content_cursor.has_more());
}

#[test]
fn term_matching_round_trips() {
    for mode in [CursorTermMatching::All, CursorTermMatching::Dynamic] {
        let cursor = SearchCursor {
            document_term_matching: Some(mode),
            ..Default::default()
        };

        let decoded = SearchCursor::decode(&cursor.encode().expect("encode")).expect("decode");

        assert_eq!(decoded.document_term_matching, Some(mode));
    }
}

#[test]
fn query_time_round_trips() {
    let cursor = SearchCursor {
        query_time_millis: Some(1_763_000_000_000),
        ..Default::default()
    };

    let decoded = SearchCursor::decode(&cursor.encode().expect("encode")).expect("decode");

    assert_eq!(decoded.query_time_millis, Some(1_763_000_000_000));
}

const ENTITY: uuid::Uuid = uuid::Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_c001);
const HIT: uuid::Uuid = uuid::Uuid::from_u128(0x5ea4_c400_0000_4000_8000_0000_0000_c002);

fn updated_at() -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::from_timestamp_millis(1_763_000_000_000).expect("a valid instant")
}

/// A page that ends between two messages of one channel in one
/// millisecond resumes after the last message it showed, not after the
/// whole tie.
#[test]
fn a_hit_id_is_the_last_search_after_value() {
    let cursor = SearchMethodCursor::UpdatedAt {
        entity_id: ENTITY,
        updated_at: updated_at(),
        hit_id: Some(HIT),
    };

    assert_eq!(
        cursor.search_after(),
        vec![
            serde_json::json!(1_763_000_000_000_i64),
            serde_json::json!(ENTITY.to_string()),
            serde_json::json!(HIT.to_string()),
        ]
    );
    let decoded = SearchMethodCursor::decode(&cursor.encode().expect("encode")).expect("decode");
    assert_eq!(decoded.search_after(), cursor.search_after());
}

/// A cursor minted before hits carried their id decodes and resumes at
/// the start of its tie, the sort value of a hit without an id.
#[test]
fn a_cursor_without_a_hit_id_resumes_at_the_start_of_its_tie() {
    let legacy = format!(
        r#"{{"UpdatedAt":{{"entity_id":"{ENTITY}","updated_at":"2025-11-13T02:13:20Z"}}}}"#
    );

    let cursor = SearchMethodCursor::decode(&BASE64.encode(legacy)).expect("legacy decodes");

    assert_eq!(
        cursor.search_after()[2],
        serde_json::json!(MISSING_HIT_ID),
        "a cursor without a hit id sorts as a hit without one"
    );
    assert_eq!(cursor.as_updated_at(), Some((ENTITY, updated_at())));
}

/// A build that predates the hit id reads a new cursor as its own,
/// ignoring the id, so a deploy that mixes the two keeps paging.
#[test]
fn a_build_without_the_hit_id_reads_a_cursor_that_has_one() {
    #[derive(serde::Deserialize)]
    enum Before {
        UpdatedAt {
            entity_id: uuid::Uuid,
            updated_at: chrono::DateTime<chrono::Utc>,
        },
    }
    let cursor = SearchMethodCursor::UpdatedAt {
        entity_id: ENTITY,
        updated_at: updated_at(),
        hit_id: Some(HIT),
    };

    let Before::UpdatedAt {
        entity_id,
        updated_at: read_at,
    } = serde_json::from_value(serde_json::to_value(&cursor).expect("serialize"))
        .expect("an older build decodes it");

    assert_eq!((entity_id, read_at), (ENTITY, updated_at()));
}

/// A hit that is its entity mints a cursor that serializes exactly as it
/// did before hit ids existed.
#[test]
fn a_cursor_without_a_hit_id_serializes_as_before() {
    let cursor = SearchMethodCursor::UpdatedAt {
        entity_id: ENTITY,
        updated_at: updated_at(),
        hit_id: None,
    };

    assert_eq!(
        serde_json::to_string(&cursor).expect("serialize"),
        format!(
            r#"{{"UpdatedAt":{{"entity_id":"{ENTITY}","updated_at":"2025-11-13T02:13:20Z"}}}}"#
        )
    );
}

#[test]
fn crm_cursor_round_trips() {
    let cursor = SearchCursor {
        crm_company_cursor: SearchCursorOption::Done,
        ..Default::default()
    };
    let decoded = SearchCursor::decode(&cursor.encode().expect("encode")).expect("decode");
    assert!(decoded.crm_company_cursor.is_done());
}

#[test]
fn is_exhausted_requires_every_source_done() {
    let mut cursor = SearchCursor {
        chat_name_cursor: SearchCursorOption::Done,
        content_cursor: SearchCursorOption::Done,
        project_name_cursor: SearchCursorOption::Done,
        crm_company_cursor: SearchCursorOption::Done,
        channel_name_cursor: SearchCursorOption::Done,
        document_term_matching: None,
        query_time_millis: None,
    };
    assert!(cursor.is_exhausted());

    cursor.crm_company_cursor = SearchCursorOption::NotDone(None);
    assert!(
        !cursor.is_exhausted(),
        "a not-done CRM cursor must keep the aggregate cursor alive"
    );

    cursor.crm_company_cursor = SearchCursorOption::Done;
    cursor.channel_name_cursor = SearchCursorOption::NotDone(None);
    assert!(
        !cursor.is_exhausted(),
        "a not-done channel name cursor must keep the aggregate cursor alive"
    );
}
