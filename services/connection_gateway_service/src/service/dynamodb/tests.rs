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

    let rows = read_rows(vec![pinged_after_close, whole]).unwrap();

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

    let rows = read_rows(vec![newer]).unwrap();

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

fn document_row(connection_id: &str) -> HashMap<String, AttributeValue> {
    HashMap::from([
        (
            "PK".to_owned(),
            AttributeValue::S("#document#document-id".to_owned()),
        ),
        ("SK".to_owned(), AttributeValue::S(connection_id.to_owned())),
        (
            "entity_type".to_owned(),
            AttributeValue::S("document".to_owned()),
        ),
        (
            "entity_id".to_owned(),
            AttributeValue::S("document-id".to_owned()),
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
            AttributeValue::S("macro|viewer@example.com".to_owned()),
        ),
    ])
}

#[test]
fn a_row_names_the_gateway_that_wrote_it_and_an_older_row_names_none() {
    let mut stamped = document_row("stamped");
    stamped.insert(
        GATEWAY_ID_ATTRIBUTE.to_owned(),
        AttributeValue::S("gateway-a".to_owned()),
    );

    let rows = read_rows(vec![stamped, document_row("legacy")]).unwrap();

    let gateways: Vec<_> = rows
        .entries
        .iter()
        .map(|entry| (entry.connection_id.as_str(), entry.gateway_id.clone()))
        .collect();
    assert_eq!(
        gateways,
        vec![
            ("stamped", Some(GatewayId::from("gateway-a"))),
            ("legacy", None),
        ]
    );
    assert!(rows.malformed.is_empty());
}

#[test]
fn a_written_row_carries_its_gateway_and_an_unstamped_one_writes_no_attribute() {
    let mut entry = read_rows(vec![document_row("connection")])
        .unwrap()
        .entries
        .remove(0);

    let unstamped: HashMap<String, AttributeValue> = serde_dynamo::to_item(&entry).unwrap();
    assert!(!unstamped.contains_key(GATEWAY_ID_ATTRIBUTE));

    entry.gateway_id = Some(GatewayId::from("gateway-a"));
    let stamped: HashMap<String, AttributeValue> = serde_dynamo::to_item(&entry).unwrap();
    assert_eq!(
        stamped.get(GATEWAY_ID_ATTRIBUTE),
        Some(&AttributeValue::S("gateway-a".to_owned()))
    );
}

#[test]
fn a_registry_item_reads_as_its_gateway_with_whatever_times_it_holds() {
    let item = HashMap::from([
        (
            "PK".to_owned(),
            AttributeValue::S(GATEWAY_REGISTRY_PK.to_owned()),
        ),
        ("SK".to_owned(), AttributeValue::S("gateway-a".to_owned())),
        ("booted_at".to_owned(), AttributeValue::N("1000".to_owned())),
        (
            "heartbeat_at".to_owned(),
            AttributeValue::N("4000".to_owned()),
        ),
    ]);
    assert_eq!(
        read_gateway_record(&item),
        Some(GatewayRecord {
            gateway_id: GatewayId::from("gateway-a"),
            booted_at: Some(1000),
            heartbeat_at: Some(4000),
        })
    );

    let mut partial = item.clone();
    partial.remove("heartbeat_at");
    assert_eq!(
        read_gateway_record(&partial),
        Some(GatewayRecord {
            gateway_id: GatewayId::from("gateway-a"),
            booted_at: Some(1000),
            heartbeat_at: None,
        }),
        "an entry missing a time still names its gateway, so its rows stay live"
    );

    let mut nameless = item;
    nameless.remove("SK");
    assert_eq!(read_gateway_record(&nameless), None);
}
