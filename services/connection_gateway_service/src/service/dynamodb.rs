use crate::constants::CONNECTION_ROW_TTL;
use crate::model::connection::StoredConnectionEntity;
use crate::model::tracking::{EntityConnection, UserEntityConnection};
use crate::service::connection::{ConnectionManager, ConnectionRepo};
use anyhow::{Context, Result};
use async_trait::async_trait;
use aws_sdk_dynamodb::error::ProvideErrorMetadata;
use aws_sdk_dynamodb::types::{AttributeValue, ReturnValue};
use ensure_exists::dynamodb::{CreateTableErr, DefineTable, DynamoClientWrapper};
use ensure_exists::{DoesExist, EnsureExists};
use entity_kind::{Entity, EntityType};
use futures::{StreamExt as _, stream};
use macro_env_var::env_var;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Semaphore;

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
    legacy_retire_permits: Arc<Semaphore>,
}

const CONNECTION_ID_GSI: &str = "ConnectionPkIndex";

/// At most this many background legacy-row retirement tasks run at once so a
/// burst of reads on a stale entity never stampedes DynamoDB.
const LEGACY_RETIRE_MAX_CONCURRENT: usize = 4;

/// Maximum number of pre-TTL expired rows one background retirement task
/// deletes per read; subsequent reads drain any remainder.
const LEGACY_RETIRE_BATCH_LIMIT: usize = 200;

/// Concurrent DynamoDB `DeleteItem` calls inside one background retirement task.
const LEGACY_RETIRE_DELETE_CONCURRENCY: usize = 16;

/// The attributes every connection entry has, besides its keys.
const ENTRY_ATTRIBUTES: [&str; 5] = [
    "entity_type",
    "entity_id",
    "connection_id",
    "created_at",
    "user_id",
];

/// The attribute the table's TTL deletes a row by, in Unix epoch seconds.
const EXPIRES_AT: &str = "expires_at";

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

/// The `expires_at` of a row written or refreshed at `millis`.
fn expires_at(millis: u64) -> AttributeValue {
    AttributeValue::N((millis / 1000 + CONNECTION_ROW_TTL.as_secs()).to_string())
}

/// Whether a row is past its `expires_at` at `now` (epoch seconds). DynamoDB
/// deletes expired rows only eventually, so reads check too.
fn is_expired(item: &HashMap<String, AttributeValue>, now: u64) -> bool {
    item.get(EXPIRES_AT)
        .and_then(|value| value.as_n().ok())
        .and_then(|value| value.parse::<u64>().ok())
        .is_some_and(|expires_at| expires_at <= now)
}

/// Whether a legacy row written before `expires_at` existed is past
/// [`CONNECTION_ROW_TTL`] at `now` (epoch seconds), based on its `last_ping`
/// or `created_at` (stored in epoch milliseconds).
///
/// DynamoDB TTL never deletes rows lacking `expires_at`, so reads both skip
/// them and retire them asynchronously.
fn is_expired_legacy(item: &HashMap<String, AttributeValue>, now: u64) -> bool {
    if item.contains_key(EXPIRES_AT) {
        return false;
    }
    // `StoredConnectionEntity.last_ping` serializes `None` as DynamoDB `NULL`,
    // so parse each attribute independently before falling back to `created_at`.
    let parse_ms = |name: &str| {
        item.get(name)
            .and_then(|value| value.as_n().ok())
            .and_then(|value| value.parse::<u64>().ok())
    };
    let last_seen_ms = parse_ms("last_ping").or_else(|| parse_ms("created_at"));
    last_seen_ms
        .is_some_and(|millis| (millis / 1000).saturating_add(CONNECTION_ROW_TTL.as_secs()) <= now)
}

/// The item stored for `entry`, stamped to expire [CONNECTION_ROW_TTL] after
/// it was created.
fn entry_item(entry: &StoredConnectionEntity) -> Result<HashMap<String, AttributeValue>> {
    let mut item: HashMap<String, AttributeValue> = serde_dynamo::to_item(entry)?;
    item.insert(EXPIRES_AT.to_owned(), expires_at(entry.created_at));
    Ok(item)
}

/// A legacy row written without `expires_at` whose timestamp is past
/// [`CONNECTION_ROW_TTL`].
#[derive(Debug, PartialEq, Eq)]
struct LegacyExpiredRow {
    pk: String,
    sk: String,
}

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

/// Unexpired rows read from the table, split into connection entries,
/// malformed rows, and legacy pre-TTL expired rows.
#[derive(Debug, Default)]
struct ReadRows {
    entries: Vec<StoredConnectionEntity>,
    malformed: Vec<MalformedRow>,
    expired_legacy: Vec<LegacyExpiredRow>,
}

fn read_rows(items: Vec<HashMap<String, AttributeValue>>, now: u64) -> Result<ReadRows> {
    let mut rows = ReadRows::default();
    for item in items.into_iter().filter(|item| !is_expired(item, now)) {
        let key = |name: &str| {
            item.get(name)
                .and_then(|value| value.as_s().ok())
                .cloned()
                .with_context(|| format!("connection row without a {name} key"))
        };
        let (pk, sk) = (key("PK")?, key("SK")?);
        if is_expired_legacy(&item, now) {
            rows.expired_legacy.push(LegacyExpiredRow { pk, sk });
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
        let ReadRows {
            entries,
            malformed,
            expired_legacy,
        } = read_rows(items, now_millis() / 1000)?;
        if !expired_legacy.is_empty() {
            self.retire_legacy_in_background(expired_legacy);
        }
        for row in malformed {
            if row.missing.is_empty() {
                tracing::warn!(
                    connection_id = %row.sk,
                    "skipping a connection row this instance cannot read"
                );
                continue;
            }
            let retired = self.retire(&row).await;
            tracing::warn!(
                connection_id = %row.sk,
                missing = ?row.missing,
                retired = retired.is_ok(),
                error = ?retired.err(),
                "skipping a connection row missing entry attributes"
            );
        }
        Ok(entries)
    }

    /// Asynchronously deletes legacy rows that lack `expires_at` and are past
    /// [`CONNECTION_ROW_TTL`] without blocking the caller's read. Uses a
    /// conditional `attribute_not_exists(#expires_at)` check so a row refreshed
    /// with a real TTL concurrently is never deleted.
    fn retire_legacy_in_background(&self, mut rows: Vec<LegacyExpiredRow>) {
        let Ok(permit) = Arc::clone(&self.legacy_retire_permits).try_acquire_owned() else {
            return;
        };
        let remaining = rows.len().saturating_sub(LEGACY_RETIRE_BATCH_LIMIT);
        rows.truncate(LEGACY_RETIRE_BATCH_LIMIT);
        let client = self.client.clone();
        let table_name = self.table_exists.as_ref().to_owned();
        tokio::spawn(async move {
            let _permit = permit;
            let results: Vec<Result<()>> = stream::iter(rows.into_iter().map(|row| {
                let client = client.clone();
                let table_name = table_name.clone();
                async move {
                    match client
                        .delete_item()
                        .table_name(&table_name)
                        .key("PK", AttributeValue::S(row.pk))
                        .key("SK", AttributeValue::S(row.sk))
                        .condition_expression("attribute_not_exists(#expires_at)")
                        .expression_attribute_names("#expires_at", EXPIRES_AT)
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
                        Err(e) => Err(aws_sdk_dynamodb::Error::from(e))
                            .context("failed to delete legacy expired row"),
                    }
                }
            }))
            .buffer_unordered(LEGACY_RETIRE_DELETE_CONCURRENCY)
            .collect()
            .await;

            let failed = results.iter().filter(|result| result.is_err()).count();
            let retired = results.len() - failed;
            if failed > 0 {
                let first = results.iter().find_map(|result| result.as_ref().err());
                tracing::warn!(
                    retired,
                    failed,
                    remaining,
                    error = ?first,
                    "retired legacy expired connection rows with errors"
                );
            } else {
                tracing::info!(retired, remaining, "retired legacy expired connection rows");
            }
        });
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
        let stored_connection = StoredConnectionEntity::from(connection);
        let item = entry_item(&stored_connection)?;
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
        names.insert("#expires_at".to_string(), EXPIRES_AT.to_string());

        let res = match self
            .client
            .update_item()
            .table_name(self.table_exists.as_ref())
            .key("PK", AttributeValue::S(pk.clone()))
            .key("SK", AttributeValue::S(sk.clone()))
            .update_expression("SET #last_ping = :timestamp, #expires_at = :expires_at")
            .condition_expression("attribute_exists(#entity_type)")
            .set_expression_attribute_names(Some(names))
            .expression_attribute_values(":timestamp", AttributeValue::N(timestamp.to_string()))
            .expression_attribute_values(":expires_at", expires_at(timestamp))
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
        names.insert("#expires_at".to_string(), EXPIRES_AT.to_string());

        self.client
            .update_item()
            .table_name(self.table_exists.as_ref())
            .key("PK", AttributeValue::S(pk))
            .key("SK", AttributeValue::S(sk))
            .update_expression("SET #last_ping = :timestamp, #expires_at = :expires_at")
            .condition_expression("attribute_exists(#entity_type)")
            .set_expression_attribute_names(Some(names))
            .expression_attribute_values(":timestamp", AttributeValue::N(timestamp.to_string()))
            .expression_attribute_values(":expires_at", expires_at(timestamp))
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

    async fn refresh_connection_expiry(&self, connection_id: &str) -> Result<()> {
        let rows = self
            .client
            .query()
            .table_name(self.table_exists.as_ref())
            .index_name(CONNECTION_ID_GSI)
            .key_condition_expression("SK = :connection_id")
            .expression_attribute_values(
                ":connection_id",
                AttributeValue::S(connection_id.to_string()),
            )
            .projection_expression("PK, SK")
            .send()
            .await?
            .items
            .unwrap_or_default();
        let expires_at = expires_at(now_millis());

        for row in rows {
            let (Some(pk), Some(sk)) = (row.get("PK"), row.get("SK")) else {
                continue;
            };
            match self
                .client
                .update_item()
                .table_name(self.table_exists.as_ref())
                .key("PK", pk.clone())
                .key("SK", sk.clone())
                .update_expression("SET #expires_at = :expires_at")
                // Never re-create a row deleted since the query.
                .condition_expression("attribute_exists(#entity_type)")
                .expression_attribute_names("#expires_at", EXPIRES_AT)
                .expression_attribute_names("#entity_type", "entity_type")
                .expression_attribute_values(":expires_at", expires_at.clone())
                .send()
                .await
            {
                Ok(_) => {}
                Err(e)
                    if e.as_service_error().and_then(|se| se.code())
                        == Some("ConditionalCheckFailedException") => {}
                Err(e) => {
                    return Err(aws_sdk_dynamodb::Error::from(e))
                        .context("failed to refresh row expiry");
                }
            }
        }

        Ok(())
    }
}

/// function which attempts to create a dynamodb backed [ConnectionManager]
/// this function will guarantee that the table exists
pub async fn create_dynamo_db_connection_manager(
    client: aws_sdk_dynamodb::Client,
) -> Result<ConnectionManager, anyhow::Error> {
    let table_name = ConnectionGatewayTable::new()?;
    let wrapper = DynamoClientWrapper {
        client: &client,
        table_name,
    };
    let table_exists = wrapper.ensure_exists().await?;

    let persistence = DynamoDbConnectionGatewayPersistence {
        client,
        table_exists,
        legacy_retire_permits: Arc::new(Semaphore::new(LEGACY_RETIRE_MAX_CONCURRENT)),
    };

    Ok(ConnectionManager::new(persistence))
}

#[cfg(test)]
mod tests;
