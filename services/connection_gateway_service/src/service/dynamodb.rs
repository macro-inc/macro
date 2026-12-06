use crate::model::connection::StoredConnectionEntity;
use crate::model::message::uuid_field;
use crate::model::tracking::{EntityConnection, UserEntityConnection};
use crate::service::connection::{ConnectionManager, ConnectionRepo, OrphanRemoval};
use crate::service::gateway_registry::{
    GatewayRecord, GatewayRegistry, Recorded, parse_gateway_id,
};
use anyhow::{Context, Result};
use async_trait::async_trait;
use aws_sdk_dynamodb::error::{ProvideErrorMetadata, SdkError};
use aws_sdk_dynamodb::operation::delete_item::builders::DeleteItemFluentBuilder;
use aws_sdk_dynamodb::operation::update_item::builders::UpdateItemFluentBuilder;
use aws_sdk_dynamodb::types::{AttributeValue, ReturnValue};
use connection_gateway_models::fanout::GatewayId;
use ensure_exists::dynamodb::{CreateTableErr, DefineTable, DynamoClientWrapper};
use ensure_exists::{DoesExist, EnsureExists};
use macro_env_var::env_var;
use model_entity::{Entity, EntityType};
use std::collections::HashMap;

env_var! {
    #[derive(Debug, Clone)]
    pub struct ConnectionGatewayTable;
}

impl DefineTable for ConnectionGatewayTable {
    async fn create_table(&self, client: &aws_sdk_dynamodb::Client) -> Result<(), CreateTableErr> {
        let table_name = self.as_ref();

        client
            .create_table()
            .table_name(table_name)
            .key_schema(
                aws_sdk_dynamodb::types::KeySchemaElement::builder()
                    .attribute_name("PK")
                    .key_type(aws_sdk_dynamodb::types::KeyType::Hash)
                    .build()
                    .map_err(aws_sdk_dynamodb::Error::from)?,
            )
            .key_schema(
                aws_sdk_dynamodb::types::KeySchemaElement::builder()
                    .attribute_name("SK")
                    .key_type(aws_sdk_dynamodb::types::KeyType::Range)
                    .build()
                    .map_err(aws_sdk_dynamodb::Error::from)?,
            )
            .attribute_definitions(
                aws_sdk_dynamodb::types::AttributeDefinition::builder()
                    .attribute_name("PK")
                    .attribute_type(aws_sdk_dynamodb::types::ScalarAttributeType::S)
                    .build()
                    .map_err(aws_sdk_dynamodb::Error::from)?,
            )
            .attribute_definitions(
                aws_sdk_dynamodb::types::AttributeDefinition::builder()
                    .attribute_name("SK")
                    .attribute_type(aws_sdk_dynamodb::types::ScalarAttributeType::S)
                    .build()
                    .map_err(aws_sdk_dynamodb::Error::from)?,
            )
            .global_secondary_indexes(
                aws_sdk_dynamodb::types::GlobalSecondaryIndex::builder()
                    .index_name("ConnectionPkIndex")
                    .key_schema(
                        aws_sdk_dynamodb::types::KeySchemaElement::builder()
                            .attribute_name("SK")
                            .key_type(aws_sdk_dynamodb::types::KeyType::Hash)
                            .build()
                            .map_err(aws_sdk_dynamodb::Error::from)?,
                    )
                    .key_schema(
                        aws_sdk_dynamodb::types::KeySchemaElement::builder()
                            .attribute_name("PK")
                            .key_type(aws_sdk_dynamodb::types::KeyType::Range)
                            .build()
                            .map_err(aws_sdk_dynamodb::Error::from)?,
                    )
                    .projection(
                        aws_sdk_dynamodb::types::Projection::builder()
                            .projection_type(aws_sdk_dynamodb::types::ProjectionType::All)
                            .build(),
                    )
                    .build()
                    .map_err(aws_sdk_dynamodb::Error::from)?,
            )
            .billing_mode(aws_sdk_dynamodb::types::BillingMode::PayPerRequest)
            .send()
            .await
            .map_err(aws_sdk_dynamodb::Error::from)?;

        Ok(())
    }
}

struct DynamoDbConnectionGatewayPersistence {
    client: aws_sdk_dynamodb::Client,
    table_exists: DoesExist<ConnectionGatewayTable>,
    /// This instance, recorded on every row it writes.
    gateway_id: GatewayId,
}

/// Whether a failed write failed only its condition.
fn is_condition_failure<E: ProvideErrorMetadata, R>(error: &SdkError<E, R>) -> bool {
    error.as_service_error().and_then(|se| se.code()) == Some("ConditionalCheckFailedException")
}

const CONNECTION_ID_GSI: &str = "ConnectionPkIndex";

/// The attributes every connection entry has, besides its keys.
const ENTRY_ATTRIBUTES: [&str; 5] = [
    "entity_type",
    "entity_id",
    "connection_id",
    "created_at",
    "user_id",
];

/// A row in the table that does not read as a connection entry.
#[derive(Debug, PartialEq, Eq)]
struct MalformedRow {
    pk: String,
    sk: String,
    /// The [ENTRY_ATTRIBUTES] the row lacks. A row lacking any can never be
    /// a live connection: pings wrote rows like that for entries already
    /// gone, before they checked that their row exists. A row lacking none
    /// is whole but unreadable here, such as one a newer instance wrote with
    /// an entity type this one does not know.
    missing: Vec<&'static str>,
}

/// Rows read from the table, split into connection entries and the rows that
/// are not one.
#[derive(Debug, Default)]
struct ReadRows {
    entries: Vec<StoredConnectionEntity>,
    malformed: Vec<MalformedRow>,
}

fn read_rows(items: Vec<HashMap<String, AttributeValue>>) -> Result<ReadRows> {
    let mut rows = ReadRows::default();
    for item in items {
        let key = |name: &str| {
            item.get(name)
                .and_then(|value| value.as_s().ok())
                .cloned()
                .with_context(|| format!("connection row without a {name} key"))
        };
        let (pk, sk) = (key("PK")?, key("SK")?);
        // Every connection row's partition is `#<entity_type>#<entity_id>`.
        // The connection index holds the gateway registry's items too, keyed
        // by gateway id: one is no connection row, malformed or not, and
        // must never be retired as one.
        if !pk.starts_with('#') {
            continue;
        }
        let missing = ENTRY_ATTRIBUTES
            .into_iter()
            .filter(|attribute| !item.contains_key(*attribute))
            .collect();
        match serde_dynamo::from_item(item) {
            Ok(entry) => rows.entries.push(entry),
            Err(_) => rows.malformed.push(MalformedRow { pk, sk, missing }),
        }
    }
    Ok(rows)
}

impl DynamoDbConnectionGatewayPersistence {
    /// The connection entries among `items`, deleting the rows that can never
    /// be one so they stop costing every read of their entity.
    ///
    /// A malformed row is left out rather than failing the read: it is one
    /// connection, and failing would cut off every other connection to the
    /// entity, and every other entity in a batch send beside it.
    async fn connection_entries(
        &self,
        items: Vec<HashMap<String, AttributeValue>>,
    ) -> Result<Vec<StoredConnectionEntity>> {
        let ReadRows { entries, malformed } = read_rows(items)?;
        for row in malformed {
            // The key is stored text, not a parsed id: only a UUID one is
            // recorded, so a hand-written email key never reaches a log.
            if row.missing.is_empty() {
                tracing::warn!(
                    connection_id = uuid_field(&row.sk),
                    "skipping a connection row this instance cannot read"
                );
                continue;
            }
            let retired = self.retire(&row).await;
            tracing::warn!(
                connection_id = uuid_field(&row.sk),
                missing = ?row.missing,
                retired = retired.is_ok(),
                error = ?retired.err(),
                "skipping a connection row missing entry attributes"
            );
        }
        Ok(entries)
    }

    /// Deletes a row missing entry attributes, unless a whole entry has
    /// replaced it since it was read.
    async fn retire(&self, row: &MalformedRow) -> Result<()> {
        let names: HashMap<String, String> = row
            .missing
            .iter()
            .map(|attribute| (format!("#{attribute}"), (*attribute).to_owned()))
            .collect();
        let condition = row
            .missing
            .iter()
            .map(|attribute| format!("attribute_not_exists(#{attribute})"))
            .collect::<Vec<_>>()
            .join(" AND ");

        match self
            .client
            .delete_item()
            .table_name(self.table_exists.as_ref())
            .key("PK", AttributeValue::S(row.pk.clone()))
            .key("SK", AttributeValue::S(row.sk.clone()))
            .condition_expression(condition)
            .set_expression_attribute_names(Some(names))
            .send()
            .await
        {
            Ok(_) => Ok(()),
            Err(e)
                if e.as_service_error().and_then(|se| se.code())
                    == Some("ConditionalCheckFailedException") =>
            {
                Ok(())
            }
            Err(e) => Err(aws_sdk_dynamodb::Error::from(e)).context("failed to delete row"),
        }
    }
}

#[async_trait]
impl ConnectionRepo for DynamoDbConnectionGatewayPersistence {
    async fn insert_connection_entry(
        &self,
        connection: UserEntityConnection<'_>,
    ) -> Result<StoredConnectionEntity> {
        let stored_connection = StoredConnectionEntity::new(connection, self.gateway_id.clone());
        let item = serde_dynamo::to_item(stored_connection.clone())?;
        self.client
            .put_item()
            .table_name(self.table_exists.as_ref())
            .set_item(Some(item))
            .send()
            .await
            .context("failed to put item")?;

        Ok(stored_connection)
    }

    async fn get_entries_by_entity(
        &self,
        entity: &Entity<'_>,
    ) -> Result<Vec<StoredConnectionEntity>> {
        let result = self
            .client
            .query()
            .table_name(self.table_exists.as_ref())
            .key_condition_expression("PK = :primary_key") // Just the hash key condition
            // Read right after the open, ping, or close that prompted it; an
            // eventually consistent read can miss that write and send viewers
            // a list without the user who just opened.
            .consistent_read(true)
            .expression_attribute_values(
                ":primary_key",
                AttributeValue::S(format!("#{}#{}", entity.entity_type, entity.entity_id)),
            )
            .send()
            .await?
            .items
            .context("no items found")?;

        self.connection_entries(result).await
    }

    async fn get_entries_by_connection_id(
        &self,
        connection_id: &str,
    ) -> Result<Vec<StoredConnectionEntity>> {
        let result = self
            .client
            .query()
            .table_name(self.table_exists.as_ref())
            .index_name(CONNECTION_ID_GSI)
            .key_condition_expression("SK = :connection_id") // Just the hash key condition
            .expression_attribute_values(
                ":connection_id",
                AttributeValue::S(connection_id.to_string()),
            )
            .send()
            .await?
            .items
            .context("no items found")?;

        self.connection_entries(result).await
    }

    async fn get_connection(&self, connection_id: &str) -> Result<StoredConnectionEntity> {
        let result = self
            .client
            .query()
            .table_name(self.table_exists.as_ref())
            .key_condition_expression("begins_with(PK, :user_prefix) AND SK = :connection_id")
            .expression_attribute_values(
                ":user_prefix",
                AttributeValue::S(format!("#{}", EntityType::User)),
            )
            .expression_attribute_values(
                ":connection_id",
                AttributeValue::S(connection_id.to_string()),
            )
            .send()
            .await?;

        let items = result.items.context("no items found")?;

        self.connection_entries(items)
            .await?
            .into_iter()
            .next()
            .context("no items found")
    }

    async fn get_entry_for_connection_entity(
        &self,
        entity: EntityConnection<'_>,
    ) -> Result<Option<StoredConnectionEntity>> {
        let result = self
            .client
            .query()
            .table_name(self.table_exists.as_ref())
            .key_condition_expression("PK = :primary_key AND SK = :connection_id") // Combined hash and range key conditions
            .consistent_read(true)
            .expression_attribute_values(
                ":primary_key",
                AttributeValue::S(format!(
                    "#{}#{}",
                    entity.extra.entity_type, entity.extra.entity_id
                )),
            )
            .expression_attribute_values(
                ":connection_id",
                AttributeValue::S(entity.connection_id.to_string()),
            )
            .send()
            .await?
            .items
            .context("no items found")?;

        let items = self.connection_entries(result).await?;

        if items.len() > 1 {
            tracing::warn!(
                connection_id=?entity.connection_id,
                entity=?entity,
                "there should only be one entry for a given connection_id and entity combination"
            );
        }

        Ok(items.first().cloned())
    }

    async fn remove_all_entries_for_by_connection_id(&self, connection_id: &str) -> Result<()> {
        let connection_entities = self
            .get_entries_by_connection_id(connection_id)
            .await
            .context("failed to retrieve connection entities")?;

        for connection_entity in connection_entities {
            self.client
                .delete_item()
                .table_name(self.table_exists.as_ref())
                .key("PK", AttributeValue::S(connection_entity.pk))
                .key("SK", AttributeValue::S(connection_entity.sk))
                .send()
                .await?;
        }

        Ok(())
    }

    async fn remove_entity(&self, entity: &EntityConnection<'_>) -> Result<()> {
        let entity = match self
            .get_entry_for_connection_entity(entity.clone())
            .await
            .context("failed to retrieve connection entity")?
        {
            Some(entity) => entity,
            None => {
                tracing::debug!(
                    connection_id = %entity.connection_id,
                    entity_type = %entity.extra.entity_type,
                    entity_id = %entity.extra.entity_id,
                    "Entity already removed or never existed, skipping deletion"
                );
                return Ok(());
            }
        };

        self.client
            .delete_item()
            .table_name(self.table_exists.as_ref())
            .key("PK", AttributeValue::S(entity.pk))
            .key("SK", AttributeValue::S(entity.sk))
            .send()
            .await?;

        Ok(())
    }

    async fn remove_orphaned_entry(&self, entry: &StoredConnectionEntity) -> Result<OrphanRemoval> {
        match orphan_delete(&self.client, self.table_exists.as_ref(), entry)
            .send()
            .await
        {
            Ok(_) => Ok(OrphanRemoval::Deleted),
            Err(e) if is_condition_failure(&e) => Ok(OrphanRemoval::Superseded),
            Err(e) => {
                Err(aws_sdk_dynamodb::Error::from(e)).context("failed to delete orphaned row")
            }
        }
    }

    async fn update_last_entity_ping(
        &self,
        entity: &EntityConnection<'_>,
        timestamp: u64,
    ) -> Result<Option<StoredConnectionEntity>> {
        let pk = format!("#{}#{}", entity.extra.entity_type, entity.extra.entity_id);
        let sk = entity.connection_id.to_string();

        let mut names = HashMap::new();
        names.insert("#last_ping".to_string(), "last_ping".to_string());
        names.insert("#entity_type".to_string(), "entity_type".to_string());

        let res = match self
            .client
            .update_item()
            .table_name(self.table_exists.as_ref())
            .key("PK", AttributeValue::S(pk.clone()))
            .key("SK", AttributeValue::S(sk.clone()))
            .update_expression("SET #last_ping = :timestamp")
            .condition_expression("attribute_exists(#entity_type)")
            .set_expression_attribute_names(Some(names))
            .expression_attribute_values(":timestamp", AttributeValue::N(timestamp.to_string()))
            .return_values(ReturnValue::AllNew)
            .send()
            .await
        {
            Ok(res) => res,
            Err(e)
                if e.as_service_error().and_then(|se| se.code())
                    == Some("ConditionalCheckFailedException") =>
            {
                return Ok(None);
            }
            Err(e) => anyhow::bail!("Failed to update last_ping: {}", e),
        };

        let attrs = res
            .attributes
            .context("UpdateItem returned no attributes")?;

        let entity: StoredConnectionEntity =
            serde_dynamo::from_item(attrs).context("Unable to deserialize entity")?;

        Ok(Some(entity))
    }

    async fn update_user_connection_last_ping(
        &self,
        connection_id: &str,
        user: &str,
        timestamp: u64,
    ) -> Result<()> {
        let pk = format!("#{}#{}", EntityType::User, user);
        let sk = connection_id.to_string();

        let mut names = HashMap::new();
        names.insert("#last_ping".to_string(), "last_ping".to_string());
        names.insert("#entity_type".to_string(), "entity_type".to_string());

        self.client
            .update_item()
            .table_name(self.table_exists.as_ref())
            .key("PK", AttributeValue::S(pk))
            .key("SK", AttributeValue::S(sk))
            .update_expression("SET #last_ping = :timestamp")
            .condition_expression("attribute_exists(#entity_type)")
            .set_expression_attribute_names(Some(names))
            .expression_attribute_values(":timestamp", AttributeValue::N(timestamp.to_string()))
            .send()
            .await
            .map_err(|e| {
                if e.as_service_error()
                    .and_then(|se| se.code())
                    .map(|code| code == "ConditionalCheckFailedException")
                    .unwrap_or(false)
                {
                    anyhow::anyhow!("User connection no longer exists, skipping ping update")
                } else {
                    anyhow::anyhow!("Failed to update user connection last_ping: {}", e)
                }
            })?;

        Ok(())
    }
}

/// The delete of `entry`, a row read naming a dead instance, pinned to the
/// row as read: a row since replaced (by a reconnect or for another
/// instance) has a new `created_at` or `gateway_id`, and one since pinged a
/// new `last_ping`, and stays.
fn orphan_delete(
    client: &aws_sdk_dynamodb::Client,
    table: &str,
    entry: &StoredConnectionEntity,
) -> DeleteItemFluentBuilder {
    let mut request = client
        .delete_item()
        .table_name(table)
        .key("PK", AttributeValue::S(entry.pk.clone()))
        .key("SK", AttributeValue::S(entry.sk.clone()))
        .expression_attribute_names("#gateway_id", GATEWAY_ID_ATTRIBUTE)
        .expression_attribute_names("#created_at", CREATED_AT_ATTRIBUTE)
        .expression_attribute_names("#last_ping", LAST_PING_ATTRIBUTE)
        .expression_attribute_values(
            ":created_at",
            AttributeValue::N(entry.created_at.to_string()),
        );
    if entry.gateway_id.is_none() || entry.last_ping.is_none() {
        request = request
            .expression_attribute_values(NULL_TYPE_VALUE, AttributeValue::S(NULL_TYPE.to_owned()));
    }
    let (gateway_condition, request) = match &entry.gateway_id {
        Some(gateway) => (
            "#gateway_id = :gateway_id".to_owned(),
            request
                .expression_attribute_values(":gateway_id", AttributeValue::S(gateway.0.clone())),
        ),
        None => (unset("#gateway_id"), request),
    };
    let (ping_condition, request) = match entry.last_ping {
        Some(last_ping) => (
            "#last_ping = :last_ping".to_owned(),
            request.expression_attribute_values(
                ":last_ping",
                AttributeValue::N(last_ping.to_string()),
            ),
        ),
        None => (unset("#last_ping"), request),
    };
    request.condition_expression(format!(
        "{gateway_condition} AND #created_at = :created_at AND {ping_condition}"
    ))
}

/// A condition that `name` holds no value: absent, or stored as NULL, as
/// `serde_dynamo` writes a `None` field without `skip_serializing_if` (a new
/// row's `last_ping`). `attribute_not_exists` alone fails on a NULL.
fn unset(name: &str) -> String {
    format!("(attribute_not_exists({name}) OR attribute_type({name}, {NULL_TYPE_VALUE}))")
}

/// The DynamoDB type name of NULL, and the placeholder that carries it.
const NULL_TYPE: &str = "NULL";
const NULL_TYPE_VALUE: &str = ":null_type";

/// The attribute naming the gateway instance that wrote a row.
const GATEWAY_ID_ATTRIBUTE: &str = "gateway_id";

/// The attribute holding when a row was written, in unix milliseconds.
const CREATED_AT_ATTRIBUTE: &str = "created_at";

/// The attribute holding when a row was last pinged, in unix milliseconds.
const LAST_PING_ATTRIBUTE: &str = "last_ping";

/// The registry attributes holding an instance's boot time and latest
/// heartbeat, in unix milliseconds.
const BOOTED_AT_ATTRIBUTE: &str = "booted_at";
const HEARTBEAT_AT_ATTRIBUTE: &str = "heartbeat_at";

/// The partition holding the gateway registry, one item per instance keyed
/// by its id. Entity partitions all start with `#`, so it can't collide.
const GATEWAY_REGISTRY_PK: &str = "gateway_registry";

/// The gateway registry, kept in the connection table beside the rows it
/// speaks for.
pub struct DynamoDbGatewayRegistry {
    client: aws_sdk_dynamodb::Client,
    table_name: String,
}

/// The registry entry `item` holds, or `None` unless its SK is a UUID (see
/// [parse_gateway_id]). A time it does not hold readably is `None` in the
/// record.
fn read_gateway_record(item: &HashMap<String, AttributeValue>) -> Option<GatewayRecord> {
    let number = |name: &str| item.get(name)?.as_n().ok()?.parse::<u64>().ok();
    Some(GatewayRecord {
        gateway_id: parse_gateway_id(item.get("SK")?.as_s().ok()?)?,
        booted_at: number(BOOTED_AT_ATTRIBUTE),
        heartbeat_at: number(HEARTBEAT_AT_ATTRIBUTE),
    })
}

/// Whether a heartbeat may create its entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HeartbeatWrite {
    /// The first, which creates it.
    Register,
    /// A later one, only into an entry that still exists.
    Renew,
}

/// The write of a heartbeat at `at` for `gateway`, booted at `booted_at`.
/// Both times, every time: an entry that lost one is whole again on the
/// next heartbeat. A renewal never creates the entry: one deleted stays
/// deleted, and the instance learns of it from the failed condition.
fn heartbeat_write(
    client: &aws_sdk_dynamodb::Client,
    table_name: &str,
    gateway: &GatewayId,
    booted_at: u64,
    at: u64,
    write: HeartbeatWrite,
) -> UpdateItemFluentBuilder {
    let request = client
        .update_item()
        .table_name(table_name)
        .key("PK", AttributeValue::S(GATEWAY_REGISTRY_PK.to_owned()))
        .key("SK", AttributeValue::S(gateway.0.clone()))
        .update_expression("SET #booted_at = :booted_at, #heartbeat_at = :at")
        .expression_attribute_names("#booted_at", BOOTED_AT_ATTRIBUTE)
        .expression_attribute_names("#heartbeat_at", HEARTBEAT_AT_ATTRIBUTE)
        .expression_attribute_values(":booted_at", AttributeValue::N(booted_at.to_string()))
        .expression_attribute_values(":at", AttributeValue::N(at.to_string()));
    match write {
        HeartbeatWrite::Register => request,
        HeartbeatWrite::Renew => request
            .condition_expression("attribute_exists(#sk)")
            .expression_attribute_names("#sk", "SK"),
    }
}

#[async_trait]
impl GatewayRegistry for DynamoDbGatewayRegistry {
    async fn register(&self, gateway: &GatewayId, booted_at: u64) -> Result<()> {
        heartbeat_write(
            &self.client,
            &self.table_name,
            gateway,
            booted_at,
            booted_at,
            HeartbeatWrite::Register,
        )
        .send()
        .await
        .map_err(aws_sdk_dynamodb::Error::from)
        .context("failed to register gateway")?;
        Ok(())
    }

    async fn record_heartbeat(
        &self,
        gateway: &GatewayId,
        booted_at: u64,
        at: u64,
    ) -> Result<Recorded> {
        match heartbeat_write(
            &self.client,
            &self.table_name,
            gateway,
            booted_at,
            at,
            HeartbeatWrite::Renew,
        )
        .send()
        .await
        {
            Ok(_) => Ok(Recorded::Held),
            Err(e) if is_condition_failure(&e) => Ok(Recorded::EntryDeleted),
            Err(e) => {
                Err(aws_sdk_dynamodb::Error::from(e)).context("failed to record gateway heartbeat")
            }
        }
    }

    async fn gateways(&self) -> Result<Vec<GatewayRecord>> {
        let items: Vec<HashMap<String, AttributeValue>> = self
            .client
            .query()
            .table_name(&self.table_name)
            .key_condition_expression("PK = :registry")
            // A just-registered instance must be seen: one absent from a
            // read taken after it registered is watched as missing, and its
            // rows read as orphaned once it has been missing five minutes.
            .consistent_read(true)
            .expression_attribute_values(
                ":registry",
                AttributeValue::S(GATEWAY_REGISTRY_PK.to_owned()),
            )
            .into_paginator()
            .items()
            .send()
            .collect::<Result<_, _>>()
            .await
            .map_err(aws_sdk_dynamodb::Error::from)
            .context("failed to read the gateway registry")?;

        Ok(items
            .iter()
            .filter_map(|item| {
                let record = read_gateway_record(item);
                match &record {
                    None => tracing::warn!(
                        "a gateway registry item has no UUID key; it is skipped, so the gateway \
                         it may name counts as missing"
                    ),
                    Some(record) if record.booted_at.is_none() || record.heartbeat_at.is_none() => {
                        tracing::warn!(
                            gateway_id = record.gateway_id.0.as_str(),
                            "a gateway registry item is missing attributes; nothing is concluded \
                             from what it lacks"
                        );
                    }
                    Some(_) => {}
                }
                record
            })
            .collect())
    }

    async fn forget(&self, gateway: &GatewayId, heartbeat_at: u64) -> Result<()> {
        match self
            .client
            .delete_item()
            .table_name(&self.table_name)
            .key("PK", AttributeValue::S(GATEWAY_REGISTRY_PK.to_owned()))
            .key("SK", AttributeValue::S(gateway.0.clone()))
            .condition_expression("#heartbeat_at = :heartbeat_at")
            .expression_attribute_names("#heartbeat_at", HEARTBEAT_AT_ATTRIBUTE)
            .expression_attribute_values(
                ":heartbeat_at",
                AttributeValue::N(heartbeat_at.to_string()),
            )
            .send()
            .await
        {
            Ok(_) => Ok(()),
            Err(e) if is_condition_failure(&e) => Ok(()),
            Err(e) => Err(aws_sdk_dynamodb::Error::from(e)).context("failed to forget gateway"),
        }
    }
}

/// Creates the DynamoDB backed [ConnectionManager] for gateway instance
/// `gateway_id`, and the registry it records itself in, ensuring the table
/// exists.
pub fn create_dynamo_db_connection_manager(
    client: aws_sdk_dynamodb::Client,
    gateway_id: GatewayId,
) -> impl Future<Output = Result<(ConnectionManager, DynamoDbGatewayRegistry), anyhow::Error>> + Send
{
    create_dynamo_db_connection_manager_inner(client, gateway_id)
}

async fn create_dynamo_db_connection_manager_inner(
    client: aws_sdk_dynamodb::Client,
    gateway_id: GatewayId,
) -> Result<(ConnectionManager, DynamoDbGatewayRegistry), anyhow::Error> {
    let table_name = ConnectionGatewayTable::new()?;
    let wrapper = DynamoClientWrapper {
        client: &client,
        table_name,
    };
    let table_exists = wrapper.ensure_exists().await?;

    let registry = DynamoDbGatewayRegistry {
        client: client.clone(),
        table_name: table_exists.as_ref().to_owned(),
    };
    let persistence = DynamoDbConnectionGatewayPersistence {
        client,
        table_exists,
        gateway_id,
    };

    Ok((ConnectionManager::new(persistence), registry))
}

#[cfg(test)]
mod tests;
