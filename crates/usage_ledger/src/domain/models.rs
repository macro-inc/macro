//! What is metered, and what recording it gives back.

#[cfg(test)]
mod test;

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::Serialize;
use uuid::Uuid;

/// The namespace event ids are derived in from producers' keys.
const NAMESPACE: Uuid = Uuid::from_u128(0x0e5a_9e1e_d9e4_4c7a_8f31_5b2d_7c60_a1f3);

/// What is metered, by its `usage_sku` name. Each producer adds its SKUs
/// here and seeds their `usage_sku` rows (and prices) in a migration.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    PartialOrd,
    Ord,
    Serialize,
    strum::EnumString,
    strum::Display,
    strum::IntoStaticStr,
    strum::EnumIter,
)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum Sku {
    /// A minute a teammate's computer was awake.
    #[strum(serialize = "computer.time.standard")]
    #[serde(rename = "computer.time.standard")]
    ComputerTimeStandard,
    /// A mailbox created for a teammate.
    #[strum(serialize = "mail.inbox.created")]
    #[serde(rename = "mail.inbox.created")]
    MailInboxCreated,
    /// A message sent, replied to or forwarded.
    #[strum(serialize = "mail.message.sent")]
    #[serde(rename = "mail.message.sent")]
    MailMessageSent,
    /// A list or read of messages.
    #[strum(serialize = "mail.message.read")]
    #[serde(rename = "mail.message.read")]
    MailMessageRead,
}

impl Sku {
    /// The `usage_sku` name.
    pub fn as_str(self) -> &'static str {
        self.into()
    }

    /// Its kind: `usage_sku.kind`, the part of the name before the first dot.
    pub fn kind(self) -> UsageKind {
        match self {
            Self::ComputerTimeStandard => UsageKind::Computer,
            Self::MailInboxCreated | Self::MailMessageSent | Self::MailMessageRead => {
                UsageKind::Mail
            }
        }
    }
}

/// What kind of thing a SKU meters: the part of its name before the first
/// dot.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, strum::Display, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
#[serde(rename_all = "snake_case")]
pub enum UsageKind {
    /// Computer time.
    Computer,
    /// Mail calls.
    Mail,
}

/// What one unit of a SKU is (`usage_sku.unit`).
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "usage_unit", rename_all = "snake_case")
)]
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, strum::EnumString, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum UsageUnit {
    /// A minute.
    Minute,
    /// A call.
    Call,
}

/// A SKU's list price in effect at a moment, for showing the rate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub struct ListPrice {
    /// The SKU.
    pub sku: Sku,
    /// What one unit is.
    pub unit: UsageUnit,
    /// What we charge per unit, in micro-dollars, as a decimal string (a
    /// unit can cost a fraction of a micro-dollar): parse it as a decimal,
    /// never a float. `"3500"` a minute is $0.21 an hour.
    pub price_micros_per_unit: String,
    /// Always `USD`.
    pub currency: Currency,
    /// Since when.
    pub effective_from: DateTime<Utc>,
}

/// The currency prices are in (`usage_price.currency`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[cfg_attr(feature = "schema", derive(utoipa::ToSchema))]
pub enum Currency {
    /// US dollars.
    #[serde(rename = "USD")]
    Usd,
}

/// Which bill pays for a SKU (`usage_sku.pool`).
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    strum::EnumString,
    strum::Display,
    strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "usage_pool", rename_all = "snake_case")
)]
pub enum Pool {
    /// The teammate's bill.
    TeammateBill,
    /// Cost only: never billed.
    Absorbed,
}

/// A producer's idempotency key: the same key is the same event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyKey(String);

impl IdempotencyKey {
    /// A key, when it is 1 to 512 characters with no control characters.
    pub fn new(key: &str) -> Result<Self, RecordError> {
        if key.is_empty() || key.chars().count() > 512 || key.chars().any(char::is_control) {
            return Err(RecordError::InvalidInput(
                "a key is 1 to 512 characters, none of them control characters".to_string(),
            ));
        }
        Ok(Self(key.to_string()))
    }

    /// The event id the key names.
    pub fn event_id(&self) -> Uuid {
        Uuid::new_v5(&NAMESPACE, self.0.as_bytes())
    }
}

/// What a use was for (`usage_event.entity_type`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, strum::EnumString, strum::IntoStaticStr,
)]
#[strum(serialize_all = "snake_case")]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "outbound", derive(sqlx::Type))]
#[cfg_attr(
    feature = "outbound",
    sqlx(type_name = "usage_entity_type", rename_all = "snake_case")
)]
pub enum EntityType {
    /// A Macro computer, by its id.
    Computer,
    /// A teammate's mailbox, by its id.
    Mailbox,
}

/// What a use was for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntityRef {
    /// Its type.
    pub entity_type: EntityType,
    /// Its id.
    pub entity_id: String,
}

/// One metered use, as its producer records it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewUsage {
    /// The producer's key: repeating it records nothing new.
    pub key: IdempotencyKey,
    /// What was used.
    pub sku: Sku,
    /// How many units.
    pub quantity: u64,
    /// When; it picks the price.
    pub occurred_at: DateTime<Utc>,
    /// The team, when there is one; it picks a team's own price.
    pub team_id: Option<Uuid>,
    /// The person the use is for (an agent's owner, or the agent).
    pub user_id: MacroUserIdStr<'static>,
    /// The agent teammate that used it, if any.
    pub agent_user_id: Option<MacroUserIdStr<'static>>,
    /// What it was for.
    pub entity: EntityRef,
}

/// A recorded use, as priced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedUsage {
    /// The event.
    pub id: Uuid,
    /// What it cost us, in micro-dollars.
    pub cost_micros: i64,
    /// What we charge for it, in micro-dollars; zero when not billable.
    pub price_micros: i64,
    /// Whether it is billed.
    pub billable: bool,
    /// The bill that pays for it.
    pub pool: Pool,
    /// Whether the key was recorded before: nothing new was recorded, and
    /// this is the first record.
    pub replayed: bool,
}

/// Whose use a read sums.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UsageScope {
    /// An agent teammate's (`agent_user_id`), whoever pays.
    Agent(MacroUserIdStr<'static>),
}

/// The use of one SKU over a period, summed from the hourly rollups.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageTotal {
    /// What was used.
    pub sku: Sku,
    /// The bill that pays for it.
    pub pool: Pool,
    /// Events.
    pub events: i64,
    /// Units (minutes, calls), as a decimal string.
    pub quantity: String,
    /// What it cost us, in micro-dollars.
    pub cost_micros: i64,
    /// What it is priced at, in micro-dollars.
    pub price_micros: i64,
    /// What of that is billed, in micro-dollars: what the owner pays.
    pub billable_price_micros: i64,
}

/// Why a use was not recorded.
#[derive(Debug, thiserror::Error)]
pub enum RecordError {
    /// The request breaks a rule.
    #[error("{0}")]
    InvalidInput(String),
    /// The SKU has no `usage_sku` row: its migration has not run.
    #[error("no SKU {0}")]
    UnknownSku(Sku),
    /// The SKU has no price in effect then.
    #[error("{sku} has no price at {at}")]
    Unpriced {
        /// The SKU.
        sku: Sku,
        /// When.
        at: DateTime<Utc>,
    },
    /// The key was recorded before for a different use.
    #[error("the key was recorded for a different use")]
    Conflict,
    /// Storage failed; retry with the same key.
    #[error("usage ledger storage failed")]
    Storage(rootcause::Report),
}
