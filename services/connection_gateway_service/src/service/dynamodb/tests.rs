use super::*;
use crate::service::gateway_registry::new_gateway_id;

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
    let gateway = new_gateway_id();
    let item = HashMap::from([
        (
            "PK".to_owned(),
            AttributeValue::S(GATEWAY_REGISTRY_PK.to_owned()),
        ),
        ("SK".to_owned(), AttributeValue::S(gateway.0.clone())),
        ("booted_at".to_owned(), AttributeValue::N("1000".to_owned())),
        (
            "heartbeat_at".to_owned(),
            AttributeValue::N("4000".to_owned()),
        ),
    ]);
    assert_eq!(
        read_gateway_record(&item),
        Some(GatewayRecord {
            gateway_id: gateway.clone(),
            booted_at: Some(1000),
            heartbeat_at: Some(4000),
        })
    );

    let mut partial = item.clone();
    partial.remove("heartbeat_at");
    assert_eq!(
        read_gateway_record(&partial),
        Some(GatewayRecord {
            gateway_id: gateway,
            booted_at: Some(1000),
            heartbeat_at: None,
        }),
        "an entry missing a time still names its gateway, so its rows stay live"
    );

    let mut misnamed = item.clone();
    misnamed.insert("SK".to_owned(), AttributeValue::S("gateway-a".to_owned()));
    assert_eq!(
        read_gateway_record(&misnamed),
        None,
        "no instance mints that id"
    );

    let mut nameless = item;
    nameless.remove("SK");
    assert_eq!(read_gateway_record(&nameless), None);
}

fn orphaned_entry(gateway: Option<&str>, last_ping: Option<u64>) -> StoredConnectionEntity {
    StoredConnectionEntity {
        pk: "#document#document-id".to_owned(),
        sk: "connection-id".to_owned(),
        entity_type: EntityType::Document,
        entity_id: "document-id".to_owned(),
        connection_id: "connection-id".to_owned(),
        created_at: 1000,
        user_id: "macro|viewer@example.com".to_owned(),
        last_ping,
        gateway_id: gateway.map(GatewayId::from),
    }
}

fn offline_client() -> aws_sdk_dynamodb::Client {
    aws_sdk_dynamodb::Client::from_conf(
        aws_sdk_dynamodb::Config::builder()
            .behavior_version(aws_sdk_dynamodb::config::BehaviorVersion::latest())
            .region(aws_sdk_dynamodb::config::Region::new("us-east-1"))
            .build(),
    )
}

/// The condition and values of the delete for `entry`, checking that it
/// uses every name and value it declares, which DynamoDB requires.
fn orphan_delete_condition(
    entry: &StoredConnectionEntity,
) -> (String, HashMap<String, AttributeValue>) {
    let client = offline_client();
    let request = orphan_delete(&client, "connections", entry);
    let input = request.as_input();
    let condition = input.get_condition_expression().clone().unwrap();
    let values = input.get_expression_attribute_values().clone().unwrap();
    let names = input.get_expression_attribute_names().clone().unwrap();
    for placeholder in names.keys().chain(values.keys()) {
        assert!(
            condition.contains(placeholder.as_str()),
            "{placeholder} is declared but unused in {condition}"
        );
    }
    (condition, values)
}

#[test]
fn an_orphan_delete_applies_only_to_the_row_as_it_was_read() {
    let (condition, values) = orphan_delete_condition(&orphaned_entry(Some("dead"), Some(2000)));

    assert_eq!(
        condition,
        "#gateway_id = :gateway_id AND #created_at = :created_at AND #last_ping = :last_ping"
    );
    assert_eq!(values[":gateway_id"], AttributeValue::S("dead".to_owned()));
    assert_eq!(values[":created_at"], AttributeValue::N("1000".to_owned()));
    assert_eq!(
        values[":last_ping"],
        AttributeValue::N("2000".to_owned()),
        "a ping since the read keeps the row"
    );
}

#[test]
fn an_orphan_delete_of_a_row_never_pinged_matches_the_null_a_new_row_stores() {
    let entry = orphaned_entry(Some("dead"), None);
    let stored: HashMap<String, AttributeValue> = serde_dynamo::to_item(entry.clone()).unwrap();
    assert_eq!(
        stored["last_ping"],
        AttributeValue::Null(true),
        "a row is written with its missing ping as NULL, not without the attribute"
    );

    let (condition, values) = orphan_delete_condition(&entry);

    assert_eq!(
        condition,
        "#gateway_id = :gateway_id AND #created_at = :created_at \
         AND (attribute_not_exists(#last_ping) OR attribute_type(#last_ping, :null_type))"
    );
    assert_eq!(values[":null_type"], AttributeValue::S("NULL".to_owned()));
}

#[test]
fn an_orphan_delete_of_a_row_read_without_a_gateway_or_ping_requires_both_still_unset() {
    let (condition, values) = orphan_delete_condition(&orphaned_entry(None, None));

    assert_eq!(
        condition,
        "(attribute_not_exists(#gateway_id) OR attribute_type(#gateway_id, :null_type)) \
         AND #created_at = :created_at \
         AND (attribute_not_exists(#last_ping) OR attribute_type(#last_ping, :null_type))"
    );
    assert_eq!(values.len(), 2);
    assert_eq!(values[":null_type"], AttributeValue::S("NULL".to_owned()));
}

#[test]
fn a_registry_item_the_connection_index_returns_is_no_connection_row() {
    let registry_item = HashMap::from([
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

    let rows = read_rows(vec![registry_item, document_row("gateway-a")]).unwrap();

    assert_eq!(rows.entries.len(), 1);
    assert_eq!(
        rows.malformed,
        Vec::new(),
        "never retired as a row missing entry attributes"
    );
}

/// The condition of a heartbeat write and its names, checking that it uses
/// every name it declares, which DynamoDB requires.
fn heartbeat_condition(write: HeartbeatWrite) -> Option<(String, HashMap<String, String>)> {
    let client = offline_client();
    let request = heartbeat_write(
        &client,
        "connections",
        &GatewayId::from("gateway-a"),
        1000,
        4000,
        write,
    );
    let input = request.as_input();
    let update = input.get_update_expression().clone().unwrap();
    let names = input.get_expression_attribute_names().clone().unwrap();
    let condition = input.get_condition_expression().clone();
    for placeholder in names.keys() {
        assert!(
            update.contains(placeholder.as_str())
                || condition
                    .as_ref()
                    .is_some_and(|condition| condition.contains(placeholder.as_str())),
            "{placeholder} is declared but unused"
        );
    }
    condition.map(|condition| (condition, names))
}

#[test]
fn registering_creates_the_entry_and_a_renewal_writes_only_into_one_that_exists() {
    assert_eq!(heartbeat_condition(HeartbeatWrite::Register), None);

    let (condition, names) = heartbeat_condition(HeartbeatWrite::Renew).unwrap();
    assert_eq!(condition, "attribute_exists(#sk)");
    assert_eq!(
        names["#sk"], "SK",
        "a deleted entry stays deleted, and the instance exits"
    );
}

/// What DynamoDB answers a write whose condition fails.
const CONDITION_FAILED: &str = r#"{"__type":"com.amazonaws.dynamodb.v20120810#ConditionalCheckFailedException","message":"The conditional request failed"}"#;

/// Records a heartbeat through a registry whose DynamoDB answers with
/// `status` and `body`, as the service's JSON protocol does, without
/// retries. The double answers only the conditional renewal of this
/// gateway's entry and expects exactly one, so the replies are the
/// renewal's.
///
/// The client is built with no timeout, retries or stalled-stream check, so
/// no SDK deadline is set for a paused clock to jump to while a reply is on
/// its way.
async fn renew_against(status: u16, body: &'static str) -> Result<Recorded> {
    let server = wiremock::MockServer::start().await;
    wiremock::Mock::given(wiremock::matchers::method("POST"))
        .and(wiremock::matchers::header(
            "x-amz-target",
            "DynamoDB_20120810.UpdateItem",
        ))
        .and(wiremock::matchers::body_partial_json(serde_json::json!({
            "TableName": "connections",
            "Key": {
                "PK": { "S": GATEWAY_REGISTRY_PK },
                "SK": { "S": "gateway-a" },
            },
            "ConditionExpression": "attribute_exists(#sk)",
        })))
        .respond_with(
            wiremock::ResponseTemplate::new(status)
                .set_body_raw(body, "application/x-amz-json-1.0"),
        )
        .expect(1)
        .mount(&server)
        .await;
    let config = aws_sdk_dynamodb::Config::builder()
        .behavior_version(aws_sdk_dynamodb::config::BehaviorVersion::latest())
        .region(aws_sdk_dynamodb::config::Region::new("us-east-1"))
        .endpoint_url(server.uri())
        .credentials_provider(aws_sdk_dynamodb::config::Credentials::new(
            "test", "test", None, None, "test",
        ))
        .retry_config(aws_sdk_dynamodb::config::retry::RetryConfig::disabled())
        .stalled_stream_protection(
            aws_sdk_dynamodb::config::StalledStreamProtectionConfig::disabled(),
        )
        .build();
    DynamoDbGatewayRegistry {
        client: aws_sdk_dynamodb::Client::from_conf(config),
        table_name: "connections".to_owned(),
    }
    .record_heartbeat(&GatewayId::from("gateway-a"), 1000, 4000)
    .await
}

#[tokio::test(start_paused = true)]
async fn a_renewal_refused_for_its_condition_reads_as_a_deleted_entry() {
    assert_eq!(
        renew_against(400, CONDITION_FAILED).await.unwrap(),
        Recorded::EntryDeleted,
        "the instance exits at this heartbeat, not when its lease lapses"
    );
}

#[tokio::test(start_paused = true)]
async fn a_renewal_dynamodb_accepts_is_held_and_any_other_refusal_is_an_error() {
    assert_eq!(renew_against(200, "{}").await.unwrap(), Recorded::Held);
    let throttled = r#"{"__type":"com.amazonaws.dynamodb.v20120810#ProvisionedThroughputExceededException","message":"slow down"}"#;
    assert!(renew_against(400, throttled).await.is_err());
    assert!(renew_against(500, "{}").await.is_err());
}
