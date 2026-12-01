//! Shared read grants, their stored answers, and what the Access tab shows.

use chrono::{DateTime, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// How often a kept-up-to-date read is re-run when nothing tells it its
/// database changed.
pub const REFRESH_INTERVAL: chrono::TimeDelta = chrono::TimeDelta::hours(1);

/// How long a failed refresh waits before it is tried again.
pub const REFRESH_RETRY: chrono::TimeDelta = chrono::TimeDelta::minutes(5);

/// How long a refresher holds a read before another replica may take it.
pub const REFRESH_LEASE: chrono::TimeDelta = chrono::TimeDelta::minutes(2);

/// The largest answer a shared read stores and serves, as JSON. Every
/// reader and visitor is sent the whole answer, so a query that matches more
/// is refused at preview and approval, and a refresh that grows past it keeps
/// serving the answer stored before.
pub const MAX_ANSWER_BYTES: usize = 2 * 1024 * 1024;

/// The fixed configuration of an approved read, stored with its grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct GrantConfig {
    /// Whether the answer was stored once at approval and is never re-run.
    pub frozen: bool,
    /// Whether a kept-up-to-date read stays up to date while the artifact's
    /// public page serves. Off unless the owner chose it: a public link holds
    /// the rows a read had, so a visitor never sees rows that match later.
    #[serde(default)]
    pub current_on_public_link: bool,
}

/// A live approval of one shared read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedReadGrant {
    /// The grant.
    pub id: Uuid,
    /// The artifact document.
    pub document_id: String,
    /// The name the page asks for.
    pub name: String,
    /// The saved query approved.
    pub saved_query: Uuid,
    /// The database it reads.
    pub database_id: Uuid,
    /// Fixed at approval.
    pub config: GrantConfig,
    /// Whose access it runs with: the owner who approved it.
    pub approved_by: MacroUserIdStr<'static>,
    /// The approver's team at approval.
    pub team_id: Option<Uuid>,
    /// When.
    pub approved_at: DateTime<Utc>,
}

/// Why a grant stopped. Stored with the revoked row as its audit trail.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RevokeReason {
    /// The owner withdrew it.
    Revoked,
    /// The owner approved a changed query under the same name.
    Replaced,
    /// The approver can no longer view its database or read the query.
    AccessLost,
    /// The approver left the team they were on at approval.
    LeftTeam,
    /// Its database was deleted.
    DatabaseDeleted,
}

impl RevokeReason {
    /// As stored.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Revoked => "revoked",
            Self::Replaced => "replaced",
            Self::AccessLost => "access_lost",
            Self::LeftTeam => "left_team",
            Self::DatabaseDeleted => "database_deleted",
        }
    }
}

/// A query's answer as it is stored and served: the columns, rows, row count
/// and whether a read was cut short, as the SQL service shapes it.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    /// The answer, as JSON (`SavedQueryResult`).
    pub result: serde_json::Value,
    /// How many rows it has.
    pub row_count: u64,
}

impl Answer {
    /// How many bytes the answer is as JSON, as it is stored and served.
    pub fn json_bytes(&self) -> usize {
        struct Count(usize);
        impl std::io::Write for Count {
            fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
                self.0 += buf.len();
                Ok(buf.len())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let mut count = Count(0);
        // Writing a `Value` into a sink that never fails cannot fail.
        let _ = serde_json::to_writer(&mut count, &self.result);
        count.0
    }

    /// The answer, unless it is over [`MAX_ANSWER_BYTES`].
    pub fn within_limit(self) -> Result<Self, AnswerTooLarge> {
        let bytes = self.json_bytes();
        if bytes > MAX_ANSWER_BYTES {
            return Err(AnswerTooLarge { bytes });
        }
        Ok(self)
    }
}

/// An answer over [`MAX_ANSWER_BYTES`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnswerTooLarge {
    /// How many bytes it is as JSON.
    pub bytes: usize,
}

/// A grant's stored answer.
#[derive(Debug, Clone, PartialEq)]
pub struct StoredAnswer {
    /// The answer.
    pub answer: Answer,
    /// When it was run.
    pub refreshed_at: DateTime<Utc>,
}

/// What a saved query reads, as the person asking can see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryTarget {
    /// The one database it reads.
    pub database_id: Uuid,
    /// That database's name.
    pub database_name: String,
}

/// Running a saved query as a person.
#[derive(Debug, Clone, PartialEq)]
pub enum QueryRun {
    /// It ran.
    Answered(Answer),
    /// The person can no longer read the query or view its database, or
    /// either is gone.
    NoAccess,
}

/// Where a shared read stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "inbound", derive(utoipa::ToSchema))]
#[serde(rename_all = "snake_case")]
pub enum SharedReadStatus {
    /// Approved, and the current version declares the approved query.
    Approved,
    /// Declared and never approved: it shows nothing.
    Waiting,
    /// Approved, but the current version declares another query, which waits
    /// while the approved one keeps serving.
    Changed,
    /// Approved and still serving, but the current version no longer
    /// declares it.
    Undeclared,
}

/// One shared read as the Access tab lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedReadState {
    /// The name the page asks for.
    pub name: String,
    /// Where it stands.
    pub status: SharedReadStatus,
    /// The query the current version declares.
    pub declared_query: Option<Uuid>,
    /// The live grant, when there is one.
    pub grant: Option<SharedReadGrant>,
    /// The name of the database the served query reads.
    pub database_name: Option<String>,
    /// The stored answer's row count and when it was run.
    pub row_count: Option<u64>,
    /// When the stored answer was run.
    pub refreshed_at: Option<DateTime<Utc>>,
}

/// A person, as the Access tab names them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Person {
    /// Their user id.
    pub user_id: MacroUserIdStr<'static>,
    /// Their name, or their email when they have none.
    pub name: String,
}

/// An artifact's shared reads, for its Access tab.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedReadsOverview {
    /// The recorded owner, the only person who approves; `None` when a team
    /// owns it, so nothing can be shared through it.
    pub owner: Option<Person>,
    /// Whether the caller is that owner.
    pub caller_is_owner: bool,
    /// How many people can open the artifact now, and so see each approved
    /// read.
    pub audience: u64,
    /// Every read the current version declares or a live grant serves, by
    /// name.
    pub reads: Vec<SharedReadState>,
}

/// Who gains a read: of the people who can open the artifact now, those who
/// cannot open the database. Advice, not a limit: both lists change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Exposure {
    /// People who can open the artifact and not the database.
    pub cannot_open: u64,
    /// People who can open the artifact.
    pub audience: u64,
}

/// What the approval dialog shows before the owner agrees.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedReadPreview {
    /// The name the page asks for.
    pub name: String,
    /// The declared query.
    pub saved_query: Uuid,
    /// The database it reads.
    pub database_name: String,
    /// Its answer today, run with the owner's access.
    pub answer: Answer,
    /// Who gains access.
    pub exposure: Exposure,
}

/// A shared read as served to a page.
#[derive(Debug, Clone, PartialEq)]
pub struct ServedRead {
    /// The stored answer.
    pub answer: Answer,
    /// Who shared it.
    pub shared_by: Person,
    /// When the answer was run.
    pub refreshed_at: DateTime<Utc>,
    /// Whether it is frozen.
    pub frozen: bool,
}

/// An artifact that serves a read of a database, for that database's share
/// dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExposingArtifact {
    /// The artifact document.
    pub document_id: String,
    /// Its name.
    pub name: String,
    /// The names of its live reads of the database.
    pub reads: Vec<String>,
}

/// A public-link visitor whose anonymous token the public route checked for
/// this artifact. Only that route builds one: it is the visitor's whole
/// claim to read the artifact's shared reads, and it reads nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicVisitor {
    document_id: String,
}

impl PublicVisitor {
    /// A visitor of `document_id`. Call only after verifying an anonymous
    /// token issued for exactly this artifact.
    pub fn verified_for(document_id: impl Into<String>) -> Self {
        Self {
            document_id: document_id.into(),
        }
    }

    /// The artifact the token opens.
    pub fn document_id(&self) -> &str {
        &self.document_id
    }
}
