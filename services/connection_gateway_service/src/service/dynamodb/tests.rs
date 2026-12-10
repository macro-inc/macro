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
fn reads_skip_expired_rows_and_retire_stale_legacy_rows() {
    let ttl = CONNECTION_ROW_TTL.as_secs();
    let now = 2_000;
    let rows = read_rows(
        vec![
            user_row("expired", Some(now - 1)),
            user_row("expires-now", Some(now)),
            user_row("live", Some(now + 1)),
            // Legacy row without expires_at created at 1s is still within TTL at now=2000.
            user_row("recent-legacy", None),
        ],
        now,
    )
    .unwrap();

    assert_eq!(
        rows.entries
            .iter()
            .map(|entry| entry.connection_id.as_str())
            .collect::<Vec<_>>(),
        vec!["live", "recent-legacy"]
    );
    assert!(rows.malformed.is_empty());
    assert!(rows.expired_legacy.is_empty());

    // Once past CONNECTION_ROW_TTL from created_at (or last_ping), legacy rows
    // without expires_at are skipped and queued for background retirement.
    let later = 1 + ttl;
    let mut pinged_legacy = user_row("pinged-legacy", None);
    pinged_legacy.insert(
        "last_ping".to_owned(),
        AttributeValue::N(((later - 10) * 1000).to_string()),
    );
    let mut old_pinged_legacy = user_row("old-pinged-legacy", None);
    old_pinged_legacy.insert("last_ping".to_owned(), AttributeValue::N("1000".to_owned()));

    let later_rows = read_rows(
        vec![
            user_row("stale-legacy", None),
            pinged_legacy,
            old_pinged_legacy,
            user_row("live-later", Some(later + 60)),
        ],
        later,
    )
    .unwrap();

    assert_eq!(
        later_rows
            .entries
            .iter()
            .map(|entry| entry.connection_id.as_str())
            .collect::<Vec<_>>(),
        vec!["pinged-legacy", "live-later"]
    );
    assert_eq!(
        later_rows.expired_legacy,
        vec![
            LegacyExpiredRow {
                pk: "#user#macro|user@example.com".to_owned(),
                sk: "stale-legacy".to_owned(),
            },
            LegacyExpiredRow {
                pk: "#user#macro|user@example.com".to_owned(),
                sk: "old-pinged-legacy".to_owned(),
            },
        ]
    );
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

#[test]
fn unpinged_legacy_row_with_null_last_ping_expires_from_created_at() {
    let mut entry: StoredConnectionEntity =
        serde_dynamo::from_item(user_row("legacy-null-ping", None)).unwrap();
    entry.last_ping = None;
    entry.created_at = 1_000;

    // `serde_dynamo::to_item` writes `last_ping: None` as `AttributeValue::Null(true)`.
    let item: HashMap<String, AttributeValue> = serde_dynamo::to_item(&entry).unwrap();
    assert_eq!(item.get("last_ping"), Some(&AttributeValue::Null(true)));
    assert!(!item.contains_key(EXPIRES_AT));

    let ttl = CONNECTION_ROW_TTL.as_secs();
    let live = read_rows(vec![item.clone()], 1 + ttl - 1).unwrap();
    assert_eq!(live.entries.len(), 1);
    assert!(live.expired_legacy.is_empty());

    let expired = read_rows(vec![item], 1 + ttl).unwrap();
    assert!(expired.entries.is_empty());
    assert_eq!(
        expired.expired_legacy,
        vec![LegacyExpiredRow {
            pk: "#user#macro|user@example.com".to_owned(),
            sk: "legacy-null-ping".to_owned(),
        }]
    );
}
