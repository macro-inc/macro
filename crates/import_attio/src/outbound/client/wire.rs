//! Attio REST v2 answers, kept to the fields an import reads, and their
//! decoding into the domain's records.
//!
//! Every shape follows Attio's published OpenAPI document
//! (<https://api.attio.com/openapi/api>) and its reference pages:
//! - `GET /v2/self`: <https://docs.attio.com/rest-api/endpoint-reference/meta/identify>
//! - `GET /v2/objects`: <https://docs.attio.com/rest-api/endpoint-reference/objects/list-objects>
//! - `GET /v2/workspace_members`:
//!   <https://docs.attio.com/rest-api/endpoint-reference/workspace-members/list-workspace-members>
//! - `GET /v2/objects/{object}/attributes`:
//!   <https://docs.attio.com/rest-api/endpoint-reference/attributes/list-attributes>
//! - `GET /v2/objects/{object}/attributes/{attribute}/statuses`:
//!   <https://docs.attio.com/rest-api/endpoint-reference/attributes/list-statuses>
//! - `POST /v2/objects/{object}/records/query`:
//!   <https://docs.attio.com/rest-api/endpoint-reference/records/list-records>
//! - Record values by attribute type:
//!   <https://docs.attio.com/rest-api/attribute-types/attribute-types>
//!
//! A field the docs mark required is required here too: a missing one fails
//! the read as `Decode` instead of importing empty records. Errors never
//! quote an answer: serde's messages can carry the content.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer};
use uuid::Uuid;

use crate::domain::{
    AttioError, Company, Deal, DealOwner, Member, MemberId, Money, Object, Person, RecordId, Stage,
    StageId, Workspace,
};

/// Decode one answer into its documented shape.
pub(super) fn decode<T: DeserializeOwned>(
    what: &'static str,
    value: serde_json::Value,
) -> Result<T, AttioError> {
    serde_json::from_value(value)
        .map_err(|_| AttioError::Decode(format!("Attio's {what} answer has an unexpected shape")))
}

/// Every list endpoint's envelope: `{"data": [...]}`, `data` required.
#[derive(Debug, Deserialize)]
pub(super) struct List<T> {
    pub data: Vec<T>,
}

/// `GET /v2/self`. Per RFC 7662 only `active` is always present; an active
/// token carries the workspace's id and slug.
#[derive(Debug, Deserialize)]
pub(super) struct WireSelf {
    active: bool,
    /// Space-separated granted scopes.
    scope: Option<String>,
    workspace_id: Option<Uuid>,
    workspace_slug: Option<String>,
}

impl WireSelf {
    /// The token's granted scopes, when Attio lists them.
    pub fn granted(&self) -> Option<std::collections::HashSet<String>> {
        self.scope
            .as_deref()
            .map(|scope| scope.split_whitespace().map(str::to_owned).collect())
    }

    /// The token's workspace, or `NeedsReauth` for an inactive token.
    pub fn workspace(self) -> Result<Workspace, AttioError> {
        if !self.active {
            return Err(AttioError::NeedsReauth);
        }
        match (self.workspace_id, self.workspace_slug) {
            (Some(id), Some(slug)) => Ok(Workspace { id, slug }),
            _ => Err(AttioError::Decode(
                "Attio's self answer is active without its workspace".into(),
            )),
        }
    }
}

/// One `GET /v2/objects` entry. `api_slug` is required and nullable.
#[derive(Debug, Deserialize)]
pub(super) struct WireObject {
    pub id: WireObjectId,
    #[serde(deserialize_with = "present")]
    pub api_slug: Option<String>,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireObjectId {
    pub object_id: Uuid,
}

/// A required field that may be `null`: absent fails the decode, where a
/// plain `Option` field would read absent as `null`.
fn present<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::deserialize(deserializer)
}

/// One `GET /v2/workspace_members` entry; `email_address` is required.
#[derive(Debug, Deserialize)]
pub(super) struct WireMember {
    id: WireMemberId,
    email_address: String,
}

#[derive(Debug, Deserialize)]
struct WireMemberId {
    workspace_member_id: Uuid,
}

impl From<WireMember> for Member {
    fn from(wire: WireMember) -> Self {
        Self {
            id: MemberId(wire.id.workspace_member_id),
            email: wire.email_address.trim().to_lowercase(),
        }
    }
}

/// One `GET /v2/objects/{object}/attributes` entry.
#[derive(Debug, Deserialize)]
pub(super) struct WireAttribute {
    pub id: WireAttributeId,
    pub api_slug: String,
    pub is_system_attribute: bool,
    pub is_archived: bool,
}

#[derive(Debug, Deserialize)]
pub(super) struct WireAttributeId {
    pub attribute_id: Uuid,
}

/// One `GET .../attributes/stage/statuses` entry. Every flag is required: a
/// missing one would read as `false` and lose won or archived stages.
#[derive(Debug, Deserialize)]
pub(super) struct WireStatus {
    id: WireStatusId,
    title: String,
    celebration_enabled: bool,
    is_archived: bool,
}

#[derive(Debug, Deserialize)]
struct WireStatusId {
    status_id: Uuid,
}

impl From<WireStatus> for Stage {
    fn from(status: WireStatus) -> Self {
        Self {
            id: StageId(status.id.status_id),
            title: status.title,
            celebration_enabled: status.celebration_enabled,
            archived: status.is_archived,
        }
    }
}

/// One `POST /v2/objects/{object}/records/query` entry: the record's id, when
/// it was created, and its values by attribute slug, each a list of value
/// objects. All three are required.
#[derive(Debug, Deserialize)]
pub(super) struct WireRecord {
    id: WireRecordId,
    created_at: DateTime<Utc>,
    web_url: String,
    values: HashMap<String, Vec<serde_json::Value>>,
}

#[derive(Debug, Deserialize)]
struct WireRecordId {
    workspace_id: Uuid,
    object_id: Uuid,
    record_id: Uuid,
}

impl WireRecord {
    /// Whether the record belongs to this workspace's object, as a records
    /// query for it must answer.
    pub fn belongs_to(&self, workspace: Uuid, object: Uuid) -> bool {
        self.id.workspace_id == workspace && self.id.object_id == object
    }

    pub fn id(&self) -> RecordId {
        RecordId(self.id.record_id)
    }

    /// Attio's page for the record, when it is an `https` link on Attio's
    /// app host; any other link is not carried into Macro.
    fn web_url(&self) -> Option<String> {
        let url = url::Url::parse(&self.web_url).ok()?;
        (url.scheme() == "https" && url.host_str() == Some(APP_HOST)).then(|| url.into())
    }

    /// When the record was created; reads page by it.
    pub fn created_at(&self) -> DateTime<Utc> {
        self.created_at
    }
}

/// Where a value stands, from the fields every value carries: a timestamp
/// `active_from`, an `active_until` that is `null` while the value is active
/// or the timestamp it ended, and its `attribute_type`. `None` when one is
/// missing or malformed, or the type is not the attribute's.
fn activity(value: &serde_json::Value, attribute_type: &str) -> Option<Activity> {
    let timestamp = |value: &serde_json::Value| {
        value
            .as_str()
            .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
    };
    timestamp(value.get("active_from")?)?;
    if value.get("attribute_type")?.as_str()? != attribute_type {
        return None;
    }
    match value.get("active_until")? {
        serde_json::Value::Null => Some(Activity::Active),
        until => timestamp(until).map(|_| Activity::Ended),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Activity {
    Active,
    /// History: the value stopped being active.
    Ended,
}

/// Attio's app host, which records' `web_url` links point at.
const APP_HOST: &str = "app.attio.com";

/// Attribute types, as values name them
/// (<https://docs.attio.com/rest-api/attribute-types/attribute-types>).
const TEXT: &str = "text";
const DOMAIN: &str = "domain";
const PERSONAL_NAME: &str = "personal-name";
const EMAIL_ADDRESS: &str = "email-address";
const RECORD_REFERENCE: &str = "record-reference";
const STATUS: &str = "status";
const CURRENCY: &str = "currency";
const ACTOR_REFERENCE: &str = "actor-reference";

/// A `text` value.
#[derive(Debug, Deserialize)]
struct TextValue {
    value: String,
}

/// A `domain` value.
#[derive(Debug, Deserialize)]
struct DomainValue {
    domain: String,
}

/// A `personal-name` value; all three parts are required strings.
#[derive(Debug, Deserialize)]
struct PersonNameValue {
    first_name: String,
    last_name: String,
    full_name: String,
}

/// An `email-address` value.
#[derive(Debug, Deserialize)]
struct EmailValue {
    email_address: String,
}

/// A `record-reference` value.
#[derive(Debug, Deserialize)]
struct RecordReference {
    target_object: String,
    target_record_id: Uuid,
}

/// A `status` value as records answer it: the whole status.
#[derive(Debug, Deserialize)]
struct StatusValue {
    status: WireStatusReference,
}

#[derive(Debug, Deserialize)]
struct WireStatusReference {
    id: WireStatusId,
}

/// A `currency` value; the code is nullable.
#[derive(Debug, Deserialize)]
struct CurrencyValue {
    currency_value: f64,
    currency_code: Option<String>,
}

/// An `actor-reference` value; the id is nullable.
#[derive(Debug, Deserialize)]
struct ActorReference {
    referenced_actor_type: ActorType,
    /// Required, and `null` for an actor without an id.
    #[serde(deserialize_with = "present")]
    referenced_actor_id: Option<Uuid>,
}

/// Who an actor reference names. The records OpenAPI lists these four (the
/// actor reference guide lists three) and Attio says the list may grow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum ActorType {
    WorkspaceMember,
    ApiToken,
    System,
    App,
    #[serde(other)]
    Unknown,
}

/// A record's values being read, warning (by record id and slug only) about
/// a value that cannot be read instead of failing the record.
struct Values<'a> {
    object: Object,
    id: RecordId,
    url: Option<String>,
    values: HashMap<String, Vec<serde_json::Value>>,
    warnings: &'a mut Vec<String>,
}

impl<'a> Values<'a> {
    fn new(object: Object, record: WireRecord, warnings: &'a mut Vec<String>) -> Self {
        Self {
            object,
            id: record.id(),
            url: record.web_url(),
            values: record.values,
            warnings,
        }
    }

    /// Every readable active value of `slug`, an attribute of
    /// `attribute_type`.
    fn all<T: DeserializeOwned>(&mut self, slug: &str, attribute_type: &str) -> Vec<T> {
        let values = self.values.remove(slug).unwrap_or_default();
        let mut read = Vec::with_capacity(values.len());
        let mut unreadable = false;
        for value in values {
            match activity(&value, attribute_type) {
                Some(Activity::Ended) => continue,
                Some(Activity::Active) => {}
                None => {
                    unreadable = true;
                    continue;
                }
            }
            match serde_json::from_value(value) {
                Ok(value) => read.push(value),
                Err(_) => unreadable = true,
            }
        }

        if unreadable {
            self.warn(slug);
        }
        read
    }

    /// The first active value of `slug`, an attribute of `attribute_type`.
    fn first<T: DeserializeOwned>(&mut self, slug: &str, attribute_type: &str) -> Option<T> {
        self.all(slug, attribute_type).into_iter().next()
    }

    fn warn(&mut self, slug: &str) {
        self.warnings.push(format!(
            "Attio {} {}: its {slug} value could not be read, so it is left empty.",
            self.object.singular(),
            self.id
        ));
    }
}

/// The first reference to a company record.
fn company_reference(references: Vec<RecordReference>) -> Option<RecordId> {
    references
        .into_iter()
        .find(|reference| reference.target_object == Object::Companies.slug())
        .map(|reference| RecordId(reference.target_record_id))
}

pub(super) fn company(record: WireRecord, warnings: &mut Vec<String>) -> Company {
    let mut values = Values::new(Object::Companies, record, warnings);
    Company {
        name: values
            .first::<TextValue>("name", TEXT)
            .and_then(|name| text(Some(name.value))),
        domains: values
            .all::<DomainValue>("domains", DOMAIN)
            .into_iter()
            .filter_map(|domain| text(Some(domain.domain)))
            .collect(),
        url: values.url.take(),
        id: values.id,
    }
}

pub(super) fn person(record: WireRecord, warnings: &mut Vec<String>) -> Person {
    let mut values = Values::new(Object::People, record, warnings);
    let name = values.first::<PersonNameValue>("name", PERSONAL_NAME);
    let (full_name, first_name, last_name) = match name {
        Some(name) => (
            text(Some(name.full_name)),
            text(Some(name.first_name)),
            text(Some(name.last_name)),
        ),
        None => (None, None, None),
    };

    Person {
        full_name,
        first_name,
        last_name,
        emails: values
            .all::<EmailValue>("email_addresses", EMAIL_ADDRESS)
            .into_iter()
            .filter_map(|email| text(Some(email.email_address)))
            .collect(),
        company: company_reference(values.all("company", RECORD_REFERENCE)),
        url: values.url.take(),
        id: values.id,
    }
}

pub(super) fn deal(record: WireRecord, warnings: &mut Vec<String>) -> Deal {
    let mut values = Values::new(Object::Deals, record, warnings);
    let value = values
        .first::<CurrencyValue>("value", CURRENCY)
        .and_then(|value| {
            if !value.currency_value.is_finite() {
                values.warn("value");
                return None;
            }
            Some(Money {
                amount: value.currency_value,
                currency: text(value.currency_code).map(|code| code.to_uppercase()),
            })
        });
    let owner = values
        .first::<ActorReference>("owner", ACTOR_REFERENCE)
        .map(
            |actor| match (actor.referenced_actor_type, actor.referenced_actor_id) {
                (ActorType::WorkspaceMember, Some(id)) => DealOwner::Member(MemberId(id)),
                _ => DealOwner::NotAMember,
            },
        );

    Deal {
        name: values
            .first::<TextValue>("name", TEXT)
            .and_then(|name| text(Some(name.value))),
        stage: values
            .first::<StatusValue>("stage", STATUS)
            .map(|stage| StageId(stage.status.id.status_id)),
        value,
        owner,
        company: company_reference(values.all("associated_company", RECORD_REFERENCE)),
        people: values
            .all::<RecordReference>("associated_people", RECORD_REFERENCE)
            .into_iter()
            .filter(|reference| reference.target_object == Object::People.slug())
            .map(|reference| RecordId(reference.target_record_id))
            .collect(),
        url: values.url.take(),
        id: values.id,
    }
}

/// A non-empty, trimmed value.
fn text(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}
