use super::*;

#[test]
fn rows_missing_entry_attributes_are_left_out_beside_whole_entries() {
    let whole = HashMap::from([
        (
            "PK".to_owned(),
            AttributeValue::S("#user#macro|user@example.com".to_owned()),
        ),
        ("SK".to_owned(), AttributeValue::S("live".to_owned())),
        (
            "entity_type".to_owned(),
            AttributeValue::S("user".to_owned()),
        ),
        (
            "entity_id".to_owned(),
            AttributeValue::S("macro|user@example.com".to_owned()),
        ),
        (
            "connection_id".to_owned(),
            AttributeValue::S("live".to_owned()),
        ),
        (
            "created_at".to_owned(),
            AttributeValue::N("1000".to_owned()),
        ),
        (
            "user_id".to_owned(),
            AttributeValue::S("macro|user@example.com".to_owned()),
        ),
        ("last_ping".to_owned(), AttributeValue::N("2000".to_owned())),
    ]);
    // What a ping for an entry already gone used to leave behind.
    let pinged_after_close = HashMap::from([
        (
            "PK".to_owned(),
            AttributeValue::S("#user#macro|user@example.com".to_owned()),
        ),
        ("SK".to_owned(), AttributeValue::S("closed".to_owned())),
        ("last_ping".to_owned(), AttributeValue::N("3000".to_owned())),
    ]);

    let rows = read_rows(vec![pinged_after_close, whole], 0).unwrap();

    assert_eq!(
        rows.entries
            .iter()
            .map(|entry| entry.connection_id.as_str())
            .collect::<Vec<_>>(),
        vec!["live"]
    );
    assert_eq!(
        rows.malformed,
        vec![MalformedRow {
            pk: "#user#macro|user@example.com".to_owned(),
            sk: "closed".to_owned(),
            missing: vec![
                "entity_type",
                "entity_id",
                "connection_id",
                "created_at",
                "user_id"
            ],
        }]
    );
}

#[test]
fn a_whole_row_of_an_unknown_entity_type_is_malformed_but_missing_nothing() {
    let newer = HashMap::from([
        ("PK".to_owned(), AttributeValue::S("#hologram#h".to_owned())),
        ("SK".to_owned(), AttributeValue::S("connection".to_owned())),
        (
            "entity_type".to_owned(),
            AttributeValue::S("hologram".to_owned()),
        ),
        ("entity_id".to_owned(), AttributeValue::S("h".to_owned())),
        (
            "connection_id".to_owned(),
            AttributeValue::S("connection".to_owned()),
        ),
        (
            "created_at".to_owned(),
            AttributeValue::N("1000".to_owned()),
        ),
        (
            "user_id".to_owned(),
            AttributeValue::S("macro|user@example.com".to_owned()),
        ),
    ]);

    let rows = read_rows(vec![newer], 0).unwrap();

    assert!(rows.entries.is_empty());
    assert_eq!(
        rows.malformed,
        vec![MalformedRow {
            pk: "#hologram#h".to_owned(),
            sk: "connection".to_owned(),
            missing: vec![],
        }]
    );
}

fn user_row(connection_id: &str, expires_at: Option<u64>) -> HashMap<String, AttributeValue> {
    let mut row = HashMap::from([
        (
            "PK".to_owned(),
            AttributeValue::S("#user#macro|user@example.com".to_owned()),
        ),
        ("SK".to_owned(), AttributeValue::S(connection_id.to_owned())),
        (
            "entity_type".to_owned(),
            AttributeValue::S("user".to_owned()),
        ),
        (
            "entity_id".to_owned(),
            AttributeValue::S("macro|user@example.com".to_owned()),
        ),
        (
            "connection_id".to_owned(),
            AttributeValue::S(connection_id.to_owned()),
        ),
        (
            "created_at".to_owned(),
            AttributeValue::N("1000".to_owned()),
        ),
        (
            "user_id".to_owned(),
            AttributeValue::S("macro|user@example.com".to_owned()),
        ),
    ]);
    if let Some(expires_at) = expires_at {
        row.insert(
            EXPIRES_AT.to_owned(),
            AttributeValue::N(expires_at.to_string()),
        );
    }
    row
}

#[test]
fn reads_skip_expired_rows_and_keep_rows_written_before_expiry() {
    let now = 2_000;
    let rows = read_rows(
        vec![
            user_row("expired", Some(now - 1)),
            user_row("expires-now", Some(now)),
            user_row("live", Some(now + 1)),
            user_row("legacy", None),
        ],
        now,
    )
    .unwrap();

    assert_eq!(
        rows.entries
            .iter()
            .map(|entry| entry.connection_id.as_str())
            .collect::<Vec<_>>(),
        vec!["live", "legacy"]
    );
    assert!(rows.malformed.is_empty());
}

#[test]
fn a_new_entry_is_stamped_to_expire_a_ttl_after_it_was_created() {
    let entry: StoredConnectionEntity = serde_dynamo::from_item(user_row("live", None)).unwrap();

    let item = entry_item(&entry).unwrap();

    assert_eq!(
        item.get(EXPIRES_AT),
        Some(&AttributeValue::N(
            (1 + CONNECTION_ROW_TTL.as_secs()).to_string()
        ))
    );
    let read = read_rows(vec![item], 1 + CONNECTION_ROW_TTL.as_secs() - 1).unwrap();
    assert_eq!(read.entries.len(), 1, "live until its expiry");
}

#[test]
fn a_ping_pushes_the_expiry_a_ttl_past_the_ping() {
    assert_eq!(
        expires_at(10_500),
        AttributeValue::N((10 + CONNECTION_ROW_TTL.as_secs()).to_string())
    );
}
