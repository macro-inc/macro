#![deny(missing_docs)]
//! Read-only Attio CRM inventory for the reviewed importer in `crates/importers/import`,
//! read through Attio's REST v2 API on the user's connected Attio app.
//!
//! An Attio workspace's CRM records, read once for a reviewed import.

use async_trait::async_trait;
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// An Attio record id (company, person or deal).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RecordId(pub Uuid);

impl std::fmt::Display for RecordId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

/// An Attio workspace member id, as actor references name owners.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct MemberId(pub Uuid);

/// An option id of a status attribute (a deal stage).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct StageId(pub Uuid);

/// The standard objects an import reads.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Serialize,
    Deserialize,
    strum::AsRefStr,
    strum::IntoStaticStr,
    strum::Display,
    strum::EnumIter,
)]
#[serde(rename_all = "snake_case")]
#[strum(serialize_all = "snake_case")]
pub enum Object {
    /// `companies`.
    Companies,
    /// `people`.
    People,
    /// `deals`, off until a workspace turns it on.
    Deals,
}

impl Object {
    /// The object's API slug, as request paths and ledger keys name it.
    pub fn slug(self) -> &'static str {
        self.into()
    }

    /// The singular noun record pages use (`/company/<id>`).
    pub fn singular(self) -> &'static str {
        match self {
            Self::Companies => "company",
            Self::People => "person",
            Self::Deals => "deal",
        }
    }
}

/// The workspace the connection reads.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    /// Attio's workspace id; part of every ledger key, so two workspaces never collide.
    pub id: Uuid,
    /// The workspace's URL slug (`app.attio.com/<slug>`).
    pub slug: String,
}

/// A workspace member, who can own deals.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Member {
    /// Member id.
    pub id: MemberId,
    /// Login email, lowercased; matched only against the importing team's
    /// members.
    pub email: String,
}

/// One option of the deals `stage` attribute, in Attio's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    /// Option id, as a deal's `stage` value names it.
    pub id: StageId,
    /// Display title.
    pub title: String,
    /// Attio celebrates reaching it: a won stage.
    pub celebration_enabled: bool,
    /// Archived options are kept so deals still in them resolve; the plan
    /// leaves them out of the pipeline.
    pub archived: bool,
}

/// A company record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Company {
    /// Record id.
    pub id: RecordId,
    /// Attio's page for the record (its `web_url`), when that is an `https`
    /// link on `app.attio.com`.
    pub url: Option<String>,
    /// Company name.
    pub name: Option<String>,
    /// Domains, primary first.
    pub domains: Vec<String>,
}

/// A person record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Person {
    /// Record id.
    pub id: RecordId,
    /// Attio's page for the record (its `web_url`), when that is an `https`
    /// link on `app.attio.com`.
    pub url: Option<String>,
    /// Full name as Attio writes it.
    pub full_name: Option<String>,
    /// First name.
    pub first_name: Option<String>,
    /// Last name.
    pub last_name: Option<String>,
    /// Email addresses, primary first.
    pub emails: Vec<String>,
    /// The company record it belongs to.
    pub company: Option<RecordId>,
}

/// A currency amount.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Money {
    /// The amount.
    pub amount: f64,
    /// ISO 4217 code.
    pub currency: Option<String>,
}

/// A deal record.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Deal {
    /// Record id.
    pub id: RecordId,
    /// Attio's page for the record (its `web_url`), when that is an `https`
    /// link on `app.attio.com`.
    pub url: Option<String>,
    /// Deal name.
    pub name: Option<String>,
    /// Its stage.
    pub stage: Option<StageId>,
    /// Its value.
    pub value: Option<Money>,
    /// Who owns it, when Attio names an owner.
    pub owner: Option<DealOwner>,
    /// The company it is with.
    pub company: Option<RecordId>,
    /// People linked to it; Macro pipeline entries cannot hold them.
    pub people: Vec<RecordId>,
}

/// The owner a deal's actor reference names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DealOwner {
    /// A workspace member.
    Member(MemberId),
    /// An API token, the system, an actor type Attio adds later, or a member
    /// reference without an id: nobody a team member can be matched to.
    NotAMember,
}

/// Attributes a workspace added itself to one object. Their values are not imported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomAttributes {
    /// The object.
    pub object: Object,
    /// Attribute API slugs, sorted.
    pub slugs: Vec<String>,
}

/// Every record an import plans from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Inventory {
    /// The workspace.
    pub workspace: Workspace,
    /// Workspace members.
    pub members: Vec<Member>,
    /// The deals `stage` options in Attio's order; empty without deals.
    pub stages: Vec<Stage>,
    /// Companies.
    pub companies: Vec<Company>,
    /// People.
    pub people: Vec<Person>,
    /// Deals; empty when the workspace has not turned deals on.
    pub deals: Vec<Deal>,
    /// Workspace-added attributes per object.
    pub custom_attributes: Vec<CustomAttributes>,
    /// Objects or features skipped, with a reason. Ids only, never names,
    /// emails or domains.
    pub warnings: Vec<String>,
}

/// Records read so far, for planning progress.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReadProgress {
    /// Companies read.
    pub companies: usize,
    /// People read.
    pub people: usize,
    /// Deals read.
    pub deals: usize,
}

/// An OAuth scope Attio checks before a read. Each endpoint's reference page
/// names the scopes it requires (<https://docs.attio.com/rest-api/endpoint-reference/>).
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::IntoStaticStr)]
pub enum Scope {
    /// Objects, their attributes and statuses.
    #[strum(serialize = "object_configuration:read")]
    ObjectConfiguration,
    /// Workspace members.
    #[strum(serialize = "user_management:read")]
    UserManagement,
    /// Records.
    #[strum(serialize = "record_permission:read")]
    RecordPermission,
}

/// One of the error codes Attio's OpenAPI document gives its error answers
/// (`code`), the only part of an error answer an import keeps: the message
/// can name the workspace or a record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::Display, strum::EnumString)]
#[strum(serialize_all = "snake_case")]
pub enum AttioCode {
    /// 403: the token may not do this.
    Unauthorized,
    /// 403: the workspace's plan does not allow it.
    BillingError,
    /// 404.
    NotFound,
    /// 404: a referenced value does not exist.
    ValueNotFound,
    /// 400: the filter is invalid.
    FilterError,
    /// 400 or 413: a value has the wrong type.
    ValidationType,
    /// 400: a standard object is turned off.
    StandardObjectDisabled,
    /// 400: a workspace quota is used up.
    QuotaExceeded,
}

/// Reading a workspace failed. Nothing partial is returned. No variant holds
/// provider text or a request URL, so its `Display` and `Debug` are safe to
/// record in spans and logs.
#[derive(Debug, thiserror::Error)]
pub enum AttioError {
    /// The user has no Attio connection that gives API access.
    #[error("Attio is not connected")]
    NotConnected,
    /// Attio no longer accepts the connection's token; the user must connect
    /// again.
    #[error("The Attio connection must be signed in to again")]
    NeedsReauth,
    /// The token's granted scopes, as `GET /v2/self` lists them, lack one a
    /// refused read needs.
    #[error("The Attio connection may not read with the {0} scope")]
    MissingScope(Scope),
    /// Attio refused a read the token's scopes should allow (a permission or
    /// plan refusal, or one from the proxy).
    #[error("Attio refused this read{}", code.map(|code| format!(" ({code})")).unwrap_or_default())]
    Forbidden {
        /// Attio's error code, when it is one Attio documents.
        code: Option<AttioCode>,
    },
    /// Attio's object listing has deals but their stage statuses are not
    /// found, so the deals cannot be imported with their stages.
    #[error("Attio's deal stages were not found while deals are turned on")]
    DealStagesNotFound,
    /// The counted Attio connection names no vendor credential (Macro
    /// Connect), so a read through it could not be checked against an
    /// account switch; nothing is read.
    #[error("This Attio connection cannot be used for an import yet")]
    UnverifiableConnection,
    /// The user's Attio connection was replaced by another account while
    /// the workspace was read, so what was read may not be theirs any more.
    #[error("The Attio connection changed during the read; plan again")]
    ConnectionChanged,
    /// More records of one object were created at one moment than one
    /// exact-moment query can read,
    /// so the read cannot prove it has them all.
    #[error("Too many Attio {object} records were created at the same moment to read them all")]
    TooManyAtOneMoment {
        /// The object.
        object: Object,
    },
    /// Attio kept answering 429 after every retry.
    #[error("Attio is rate limiting this connection; try again later")]
    RateLimited,
    /// Attio (or the proxy in front of it) kept failing with a server error
    /// after every retry.
    #[error("Attio is unavailable ({status}); try again later")]
    Outage {
        /// The last HTTP status.
        status: u16,
    },
    /// Attio refused a read for another reason.
    #[error("Attio refused a read ({status}{})", code.map(|code| format!(", {code}")).unwrap_or_default())]
    Upstream {
        /// HTTP status.
        status: u16,
        /// Attio's error code, when it is one Attio documents.
        code: Option<AttioCode>,
    },
    /// An answer that does not match Attio's documented shape, or a
    /// repeated page. The text is fixed, never quoted from the answer.
    #[error("Invalid Attio response: {0}")]
    Decode(String),
    /// The connection lookup or the call through it failed. The cause is
    /// dropped: it can carry the proxy URL, which names the user.
    #[error("Attio could not be reached")]
    Transport,
}

/// Whether the connection a workspace was read through is still the user's
/// counted connection, on the same account. Object-safe, so it can travel
/// with the read to just before staging.
#[async_trait]
pub trait ConnectionCheck: Send + Sync {
    /// `NotConnected` when the connection is gone or turned off,
    /// `ConnectionChanged` when it is another account.
    async fn still_current(&self) -> Result<(), AttioError>;
}

/// A workspace read, with the check that its connection still stands.
pub struct Read {
    /// What was read.
    pub inventory: Inventory,
    /// Run it right before anything read is staged.
    pub connection: Box<dyn ConnectionCheck>,
}

/// Reads a user's connected Attio workspace. Object-safe so the durable
/// import engine can hold it without a type parameter.
#[async_trait]
pub trait AttioConnections: Send + Sync + 'static {
    /// Whether the user has an Attio connection to read through. Calls
    /// nothing on Attio. A connection the read could not check against an
    /// account switch is `UnverifiableConnection`. Checked for the user
    /// before a job starts.
    async fn connected(&self, user: &MacroUserIdStr<'static>) -> Result<bool, AttioError>;
    /// Read every company, person and deal, with members and deal stages,
    /// reporting counts as pages arrive, with the check to run before staging.
    /// Its calls are audited as made by import job `job`.
    async fn read(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Read, AttioError>;
    /// [`Self::read`]'s inventory alone, for a caller that stages nothing.
    async fn inventory(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        progress: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> Result<Inventory, AttioError> {
        Ok(self.read(user, job, progress).await?.inventory)
    }
}
