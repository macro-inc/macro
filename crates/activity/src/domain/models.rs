//! The activity model — the protocol domains implement and the storage
//! shape the consumer persists.
//!
//! Ownership boundary: **this crate owns what an activity is; domains own
//! what counts as activity in their domain.** Domains construct activities
//! through two doors:
//!
//! - [`Activity::common`] for [`CommonAction`]s, which are valid on every
//!   entity kind by definition — no pairing proof needed.
//! - [`Activity::from_domain`] for entity-exclusive actions, reachable only
//!   through a domain-owned type implementing [`DomainActivity`]. The domain
//!   crate is the authority on its own action vocabulary and its projection
//!   into the durable [`Action`].
//!
//! [`Activity`] itself cannot be literal-constructed (private field), so an
//! invalid pairing like a document with a `Messaged` action has no
//! expressible path into storage.

#[cfg(test)]
mod test;

use std::sync::LazyLock;

use chrono::{DateTime, NaiveDate, Utc};
use macro_user_id::user_id::MacroUserIdStr;
use model_owner::CreationPrincipal;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// A principal that can act on entities: a user or a bot, as one
/// prefix-parseable string. An agent is a bot acting with `on_behalf_of`
/// set — agent-ness is relational, not an identity kind.
pub use channel_sender::ChannelSender as Actor;

/// Who performed an action, and whose feed it belongs on.
///
/// Stored as `actor_id` plus `subject_id` (`on_behalf_of ?? actor`).
#[derive(Debug, Clone, PartialEq)]
pub enum Attribution {
    /// The principal acted for themselves. Subject equals actor.
    Direct {
        /// Who mechanically acted.
        actor: Actor<'static>,
    },
    /// A bot or the platform acted for a user. Subject is that user.
    Delegated {
        /// Who mechanically acted.
        actor: Actor<'static>,
        /// Whose activity feed this belongs on.
        subject: MacroUserIdStr<'static>,
    },
}

impl Attribution {
    /// The principal acted for themselves.
    pub fn direct(actor: Actor<'static>) -> Self {
        Self::Direct { actor }
    }

    /// A bot or the platform acted for `subject`.
    pub fn delegated(actor: Actor<'static>, subject: MacroUserIdStr<'static>) -> Self {
        Self::Delegated { actor, subject }
    }

    /// Delegated to `on_behalf_of` when set, otherwise direct. Mirrors how
    /// events carry attribution as an actor plus an optional subject.
    pub fn new(actor: Actor<'static>, on_behalf_of: Option<MacroUserIdStr<'static>>) -> Self {
        match on_behalf_of {
            Some(subject) => Self::Delegated { actor, subject },
            None => Self::Direct { actor },
        }
    }

    /// Who mechanically acted.
    pub fn actor(&self) -> Actor<'static> {
        match self {
            Self::Direct { actor } | Self::Delegated { actor, .. } => actor.clone(),
        }
    }

    /// The initiating user when this action is delegated; `None` when direct.
    pub fn on_behalf_of(&self) -> Option<MacroUserIdStr<'static>> {
        match self {
            Self::Direct { .. } => None,
            Self::Delegated { subject, .. } => Some(subject.clone()),
        }
    }
}

impl From<&CreationPrincipal> for Attribution {
    fn from(principal: &CreationPrincipal) -> Self {
        match principal {
            CreationPrincipal::User(user) => Self::direct(Actor::new_from_user(user.clone())),
            CreationPrincipal::BotForUser { bot, user } => {
                Self::delegated(Actor::new_from_bot(*bot), user.clone())
            }
            CreationPrincipal::TeamBot { bot, .. } => Self::direct(Actor::new_from_bot(bot.get())),
        }
    }
}

/// The entity-kind vocabulary activities are recorded against (re-exported
/// for domain mappings).
pub use model_entity::EntityType;

/// Namespace for deriving deterministic activity ids from source event ids.
static ACTIVITY_ID_NAMESPACE: LazyLock<Uuid> =
    LazyLock::new(|| Uuid::new_v5(&Uuid::NAMESPACE_OID, b"macro.activity_events"));

/// Actions valid on every entity kind.
#[derive(Debug, Clone, PartialEq)]
pub enum CommonAction {
    /// The entity was created.
    Created,
    /// The entity's content or metadata was edited.
    Edited,
    /// The entity was opened by its subject.
    Opened,
    /// The entity was soft-deleted.
    Deleted,
    /// A property value changed on the entity. `property` is the property
    /// definition id; `from` is unset until the source event carries the
    /// previous value; `to` is `None` when the value was cleared.
    PropertyChanged(PropertyChange),
    /// Entity presentation changed without touching content recency.
    AppearanceChanged(AppearanceChange),
}

/// Previous and new entity-owned appearance overrides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppearanceChange {
    /// Previous appearance; absent means type defaults.
    pub from: Option<model_entity::EntityAppearance>,
    /// New appearance; absent means type defaults.
    pub to: Option<model_entity::EntityAppearance>,
}

/// An appearance replacement persisted atomically with its attributed history.
#[derive(Debug, Clone)]
pub struct AppearanceUpdate {
    /// Replacement entity-owned overrides.
    pub appearance: model_entity::EntityAppearance,
    /// The principal responsible for the write, when the caller is attributed.
    pub attribution: Option<Attribution>,
    /// Stable identity for the history event of this write.
    pub event_id: Uuid,
    /// When the change was requested.
    pub occurred_at: DateTime<Utc>,
}

impl AppearanceUpdate {
    /// Describe a stored transition without inventing attribution for internal callers.
    pub fn activity(
        &self,
        entity_type: EntityType,
        entity_id: impl Into<String>,
        previous: &model_entity::EntityAppearance,
    ) -> Option<Activity> {
        if previous == &self.appearance {
            return None;
        }
        Some(Activity::attributed(
            self.event_id,
            0,
            self.attribution.clone()?,
            entity_type,
            entity_id,
            CommonAction::AppearanceChanged(AppearanceChange {
                from: (!previous.is_default()).then(|| previous.clone()),
                to: (!self.appearance.is_default()).then(|| self.appearance.clone()),
            }),
            self.occurred_at,
        ))
    }
}
/// Payload of [`Action::PropertyChanged`]. Serde-derived so the write and
/// (future) read codecs share one shape definition.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PropertyChange {
    /// Property definition id.
    pub property: String,
    /// Previous value, when known.
    pub from: Option<Value>,
    /// New value; `None` when cleared.
    pub to: Option<Value>,
}

/// Payload of [`Action::ParticipantAdded`] / [`Action::ParticipantRemoved`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ParticipantChange {
    /// The (un)added principal.
    pub participant: Actor<'static>,
}

/// Payload of [`Action::CallStarted`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallStart {
    /// The started call.
    pub call_id: String,
}

/// Payload of [`Action::AccessRequested`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AccessRequest {
    /// The request; the owning domain serves its current outcome.
    pub request_id: Uuid,
    /// The requester's profile name when they asked, so the timeline can show
    /// it before current names load. Absent on older rows and for requesters
    /// without a name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requester_name: Option<String>,
}

/// Payload of [`Action::AgentRequested`]: what an agent asked the people in
/// a channel for, frozen when it asked. The owning domain serves its current
/// state; nothing here is a secret.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgentRequest {
    /// The request; the owning domain serves its current state.
    pub request_id: Uuid,
    /// The asking agent (also the activity's actor).
    pub agent_user_id: MacroUserIdStr<'static>,
    /// What it asks for.
    #[serde(flatten)]
    pub kind: AgentRequestKind,
    /// Why, in the agent's words: shown quoted, never as instructions.
    pub purpose: String,
    /// When an unanswered request lapses.
    pub expires_at: DateTime<Utc>,
    /// The people asked to answer.
    pub addressed_to: Vec<MacroUserIdStr<'static>>,
}

/// What an agent's request asks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AgentRequestKind {
    /// A credential from the team's vault, answered with a vault item.
    Credential {
        /// What kind of credential.
        need: AgentCredentialNeed,
        /// Site the credential is for, when the agent said.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        host: Option<String>,
    },
    /// Approval of one dangerous action; `purpose` is the question.
    Approval {
        /// What makes the action dangerous.
        danger: AgentApprovalDanger,
        /// What the agent is about to do, when it sent a screenshot; `null`
        /// otherwise.
        #[serde(default)]
        screenshot: Option<AgentRequestScreenshot>,
    },
}

/// What makes the action an agent asks approval for dangerous.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentApprovalDanger {
    /// Pay for something.
    Payment,
    /// Send money to someone.
    SendMoney,
    /// Delete data.
    DeleteData,
    /// Submit something that cannot be taken back.
    IrreversibleSubmit,
    /// Share a secret with a site or person.
    ShareSecret,
    /// Post publicly.
    PostPublicly,
    /// Accept terms on the team's behalf.
    AcceptTerms,
    /// Write first to someone outside the team who hasn't written to the
    /// agent.
    ContactOutsider,
}

/// A screenshot an agent attached to a request, stored as a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentRequestScreenshot {
    /// The stored image file.
    pub file_id: String,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// The kind of credential an agent asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AgentCredentialNeed {
    /// A sign-in.
    Login,
    /// A payment card.
    Card,
    /// A one-time code.
    Code,
    /// An API key.
    ApiKey,
}

/// Payload of [`Action::RecordMerged`]. Only values the team can see are
/// stored; a teammate's private value stays in the owning domain's merge log.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordMerge {
    /// The merge, in the owning domain's merge log.
    pub merge_id: Uuid,
    /// The records merged in, with the names they had.
    pub merged: Vec<MergedRecordName>,
    /// Team-visible values the merge dropped because the entity's own won.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dropped: Vec<DroppedPropertyValue>,
}

/// A record merged into another, as it was named at the merge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MergedRecordName {
    /// The merged record's id, which now opens the entity.
    pub id: String,
    /// Its display name. When the entity or another record merged in has the
    /// same name, it is followed by what tells it apart, in parentheses: a
    /// person's primary address or company, a company's primary domain.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// A value a merge dropped.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DroppedPropertyValue {
    /// Property definition id.
    pub property: String,
    /// The merged record that held it.
    pub record: String,
    /// The value.
    pub value: Value,
}

/// Payload of [`Action::TimeLogged`]. The entry's note is never stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TimeLog {
    /// Whole minutes logged.
    pub minutes: u32,
    /// The day the time counts for, as the person chose it.
    pub entry_date: NaiveDate,
    /// How the time was logged.
    pub source: TimeLogSource,
}

/// How time was logged: typed, or saved by stopping a timer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeLogSource {
    /// Typed as a length.
    Manual,
    /// Saved by stopping a timer.
    Timer,
}

/// Task referenced by a project membership event. No task name is stored.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InitiativeTaskChange {
    /// The task document. Readers must verify task visibility before exposing this reference.
    pub task_id: String,
}

/// The durable action vocabulary — what the `action`/`action_payload`
/// columns hold. [`Action::to_columns`] is the storage codec, written out
/// explicitly; the future read path adds the inverse next to it.
///
/// This union is deliberately the one place every domain's vocabulary
/// meets: storage needs a single closed vocabulary, and reads, retention
/// policy, and the API surface stay exhaustively checkable because of it.
/// Entity-exclusive variants are reachable only through a domain's
/// [`DomainActivity`] projection.
///
/// Tags, variants, and payload fields are never renamed or repurposed —
/// stored activities are immutable and must decode forever. New payload
/// fields must tolerate absence on old rows. The stored tag is derived
/// from the variant name (strum, snake_case), so **renaming a variant is a
/// storage migration** — the pinned codec test exists to make that loud.
#[derive(Debug, Clone, PartialEq, strum::IntoStaticStr, strum::EnumDiscriminants)]
#[strum(serialize_all = "snake_case")]
#[strum_discriminants(
    name(ActionTag),
    vis(pub),
    derive(Hash, strum::EnumString, strum::IntoStaticStr),
    strum(serialize_all = "snake_case"),
    doc = "An [`Action`] without its payload: the stored `action` tag, for",
    doc = "selecting which actions a read returns."
)]
pub enum Action {
    /// The entity was created.
    Created,
    /// The entity's content or metadata was edited.
    Edited,
    /// The entity was opened by its subject.
    Opened,
    /// The entity was soft-deleted.
    Deleted,
    /// A message was sent in the entity (channel or chat).
    Messaged,
    /// An email message was sent on the thread.
    Sent,
    /// Someone submitted a response to the entity (form).
    Responded,
    /// A property value changed on the entity (see
    /// [`CommonAction::PropertyChanged`]).
    PropertyChanged(PropertyChange),
    /// A principal was added to the entity (channel membership).
    ParticipantAdded(ParticipantChange),
    /// A principal was removed from the entity (channel membership).
    ParticipantRemoved(ParticipantChange),
    /// A call was started in the entity (channel).
    CallStarted(CallStart),
    /// The entity was renamed.
    Renamed(NameChange),
    /// The entity's profile picture was set or removed.
    PictureChanged,
    /// A call finished in the entity.
    CallEnded(CallEnd),
    /// A task was added to an initiative.
    TaskAdded(InitiativeTaskChange),
    /// A task was removed from an initiative.
    TaskRemoved(InitiativeTaskChange),
    /// A history-only icon or color change.
    AppearanceChanged(AppearanceChange),
    /// A principal asked to join the entity (channel membership).
    AccessRequested(AccessRequest),
    /// Time was logged on the entity (a task).
    TimeLogged(TimeLog),
    /// Other records were merged into the entity (a CRM company or contact).
    RecordMerged(RecordMerge),
    /// An agent asked the people in the entity (a channel) for something.
    AgentRequested(AgentRequest),
}

/// The names captured when an entity is renamed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NameChange {
    /// Previous display name.
    pub from: Option<String>,
    /// New display name.
    pub to: Option<String>,
}

/// Completed call facts, independent of recording availability.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CallEnd {
    /// Call identifier.
    pub call_id: String,
    /// Duration in milliseconds.
    pub duration_ms: i64,
}

impl From<CommonAction> for Action {
    fn from(action: CommonAction) -> Self {
        match action {
            CommonAction::Created => Action::Created,
            CommonAction::Edited => Action::Edited,
            CommonAction::Opened => Action::Opened,
            CommonAction::Deleted => Action::Deleted,
            CommonAction::PropertyChanged(change) => Action::PropertyChanged(change),
            CommonAction::AppearanceChanged(change) => Action::AppearanceChanged(change),
        }
    }
}

/// The stored `action` tags that [`Action::is_view`] classifies as views.
///
/// SQL surfaces can identify views without decoding every row; the pinned
/// codec test keeps this list and `is_view` agreeing. Attribution recency
/// uses `NON_TOUCH_ACTION_TAGS` to exclude history-only changes as well.
pub const VIEW_ACTION_TAGS: &[&str] = &["opened"];

/// Actions that must not affect attribution recency or mutation ranking.
pub const NON_TOUCH_ACTION_TAGS: &[&str] = &["opened", "appearance_changed"];

impl Action {
    /// Whether this action records viewing an entity.
    pub fn is_view(&self) -> bool {
        matches!(self, Action::Opened)
    }

    /// Splits the action into its `(action, action_payload)` column values:
    /// the tag from the variant name (strum), the payload from the shared
    /// serde structs. Exhaustive, so a new variant fails compilation until
    /// its payload is decided.
    pub fn to_columns(&self) -> (&'static str, Option<Value>) {
        // Payload structs are plain data (strings, options, JSON values):
        // serialization cannot fail.
        fn payload<T: Serialize>(payload: &T) -> Option<Value> {
            Some(serde_json::to_value(payload).expect("payload structs serialize infallibly"))
        }

        let tag: &'static str = self.into();
        let payload = match self {
            Action::Created
            | Action::Edited
            | Action::Opened
            | Action::Deleted
            | Action::Messaged
            | Action::Sent
            | Action::PictureChanged
            | Action::Responded => None,
            Action::PropertyChanged(change) => payload(change),
            Action::ParticipantAdded(change) | Action::ParticipantRemoved(change) => {
                payload(change)
            }
            Action::CallStarted(start) => payload(start),
            Action::Renamed(change) => payload(change),
            Action::CallEnded(end) => payload(end),
            Action::TaskAdded(change) | Action::TaskRemoved(change) => payload(change),
            Action::AppearanceChanged(change) => payload(change),
            Action::AccessRequested(request) => payload(request),
            Action::TimeLogged(log) => payload(log),
            Action::RecordMerged(merge) => payload(merge),
            Action::AgentRequested(request) => payload(request),
        };
        (tag, payload)
    }

    /// Inverse of [`Action::to_columns`]: rebuilds the action from its stored
    /// `(action, action_payload)` column values.
    ///
    /// A payload on a payload-free tag is ignored — a newer writer may have
    /// started attaching one, and old readers must keep decoding the tag they
    /// know. The tag vocabulary is the same strum derivation `to_columns`
    /// writes with (the [`ActionTag`] discriminant enum, derived from the
    /// variant names), and the match below is exhaustive on it — a
    /// new variant fails compilation here until its decode is written.
    pub fn from_columns(tag: &str, payload: Option<&Value>) -> Result<Self, ActionDecodeError> {
        // Deserializing from `&Value` borrows; no payload clone on the read
        // hot path.
        fn parsed<T: for<'de> Deserialize<'de>>(
            payload: Option<&Value>,
        ) -> Result<T, ActionDecodeError> {
            let value = payload.ok_or(ActionDecodeError::MissingPayload)?;
            T::deserialize(value).map_err(ActionDecodeError::InvalidPayload)
        }

        let tag = tag
            .parse::<ActionTag>()
            .map_err(|_| ActionDecodeError::UnknownTag)?;
        match tag {
            ActionTag::Created => Ok(Action::Created),
            ActionTag::Edited => Ok(Action::Edited),
            ActionTag::Opened => Ok(Action::Opened),
            ActionTag::Deleted => Ok(Action::Deleted),
            ActionTag::Messaged => Ok(Action::Messaged),
            ActionTag::Sent => Ok(Action::Sent),
            ActionTag::Responded => Ok(Action::Responded),
            ActionTag::PropertyChanged => Ok(Action::PropertyChanged(parsed(payload)?)),
            ActionTag::ParticipantAdded => Ok(Action::ParticipantAdded(parsed(payload)?)),
            ActionTag::ParticipantRemoved => Ok(Action::ParticipantRemoved(parsed(payload)?)),
            ActionTag::CallStarted => Ok(Action::CallStarted(parsed(payload)?)),
            ActionTag::Renamed => Ok(Action::Renamed(parsed(payload)?)),
            ActionTag::PictureChanged => Ok(Action::PictureChanged),
            ActionTag::CallEnded => Ok(Action::CallEnded(parsed(payload)?)),
            ActionTag::TaskAdded => Ok(Action::TaskAdded(parsed(payload)?)),
            ActionTag::TaskRemoved => Ok(Action::TaskRemoved(parsed(payload)?)),
            ActionTag::AppearanceChanged => Ok(Action::AppearanceChanged(parsed(payload)?)),
            ActionTag::AccessRequested => Ok(Action::AccessRequested(parsed(payload)?)),
            ActionTag::TimeLogged => Ok(Action::TimeLogged(parsed(payload)?)),
            ActionTag::RecordMerged => Ok(Action::RecordMerged(parsed(payload)?)),
            ActionTag::AgentRequested => Ok(Action::AgentRequested(parsed(payload)?)),
        }
    }
}

/// Why one stored `(action, action_payload)` pair failed to decode.
#[derive(Debug)]
pub enum ActionDecodeError {
    /// The tag is not in this reader's vocabulary (row written by a newer
    /// deployment).
    UnknownTag,
    /// The tag requires a payload but the column is NULL.
    MissingPayload,
    /// The payload column doesn't deserialize into the tag's payload shape.
    InvalidPayload(serde_json::Error),
}

impl std::fmt::Display for ActionDecodeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ActionDecodeError::UnknownTag => write!(f, "unknown action tag"),
            ActionDecodeError::MissingPayload => write!(f, "action payload missing"),
            ActionDecodeError::InvalidPayload(e) => write!(f, "invalid action payload: {e}"),
        }
    }
}

impl std::error::Error for ActionDecodeError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ActionDecodeError::InvalidPayload(e) => Some(e),
            ActionDecodeError::UnknownTag | ActionDecodeError::MissingPayload => None,
        }
    }
}

/// A stored action as a reader sees it: decoded into the closed [`Action`]
/// vocabulary, or preserved raw when this reader can't decode it (a row
/// written by a newer deployment, or a corrupt payload). [`Action`] itself
/// stays closed — forward tolerance is a read-side concern.
#[derive(Debug, Clone, PartialEq)]
pub enum RecordedAction {
    /// An action in this reader's vocabulary.
    Known(Action),
    /// An action this reader can't decode, carried through raw.
    Unknown {
        /// The stored tag.
        tag: String,
        /// The stored payload, verbatim.
        payload: Option<Value>,
    },
}

impl RecordedAction {
    /// Total decode of the stored column pair: falls back to
    /// [`RecordedAction::Unknown`] instead of failing. The error is handed
    /// back so callers with a logging dependency can distinguish a new
    /// vocabulary word ([`ActionDecodeError::UnknownTag`], expected during
    /// rollouts) from a known tag with an undecodable payload (corruption —
    /// worth a warning). This module stays dependency-free on purpose.
    pub fn from_columns(tag: String, payload: Option<Value>) -> (Self, Option<ActionDecodeError>) {
        match Action::from_columns(&tag, payload.as_ref()) {
            Ok(action) => (RecordedAction::Known(action), None),
            Err(error) => (RecordedAction::Unknown { tag, payload }, Some(error)),
        }
    }
}

/// One activity as read back from storage — the read-side projection of an
/// `activity_events` row. Plain fields: unlike [`Activity`] there are no
/// construction invariants to seal; the row already exists.
#[derive(Debug, Clone, PartialEq)]
pub struct ActivityRecord {
    /// Originating code-mode invocation; absent for non-agent and historical activity.
    pub agent_correlation_id: Option<Uuid>,
    /// SDK display verb, absent for non-agent and historical activity.
    pub agent_verb: Option<agent_correlation::AgentVerb>,
    /// The stored activity id.
    pub id: Uuid,
    /// Who mechanically acted.
    pub actor: Actor<'static>,
    /// Whose activity this is (a principal string: `macro|…` or `bot|…`).
    pub subject_id: String,
    /// The kind of entity acted on.
    pub entity_type: EntityType,
    /// The entity acted on.
    pub entity_id: String,
    /// What they did, decoded forward-tolerantly.
    pub action: RecordedAction,
    /// When it happened.
    pub occurred_at: DateTime<Utc>,
}

/// The capability a domain implements to feed activity: given one of its
/// broker events, what activity happened?
///
/// Implemented on the domain's topic-event enum, next to it, by the crate
/// that owns it — the domain is the authority on what counts as activity
/// in its domain. Implementations match exhaustively (no `_` arm) so a new
/// event variant fails compilation until classified or explicitly dropped.
///
/// Takes the broker `event_id` rather than the envelope so this crate's
/// model surface stays free of broker dependencies; the id feeds
/// deterministic activity ids ([`activity_id`]) and the [`event_time`]
/// fallback. If the team later wants every topic event to declare its
/// activity semantics, `TopicEvent: ActivitySource` is the one-line
/// ratchet.
pub trait ActivitySource {
    /// Classifies one event into its ingest outcome.
    fn ingest(&self, event_id: Uuid) -> Ingest;
}

/// The contract a domain implements to contribute entity-exclusive
/// activity. The implementing crate is the authority on which actions its
/// entity kind supports and how they project into the durable [`Action`].
pub trait DomainActivity {
    /// The entity kind this activity applies to.
    const ENTITY_TYPE: EntityType;

    /// The entity acted on.
    fn entity_id(&self) -> &str;

    /// Total projection into the durable vocabulary.
    fn into_action(self) -> Action;
}

/// What ingesting one broker event asks of storage.
#[derive(Debug, Clone, PartialEq)]
pub enum Ingest {
    /// Insert these activities.
    Insert(Vec<Activity>),
    /// These entities were hard-deleted; purge their activities.
    Purge(Vec<(EntityType, String)>),
    /// The event carries no activity: pipeline noise, or a mutation with no
    /// actor (unattributable activities are dropped until a system principal
    /// exists).
    Ignore,
}

/// Who may still show the rows a purge removed, read in the same statement
/// that removes them: the entity's grants are already gone by then, so the
/// rows are the only record of who held them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PurgedActivity {
    /// Each removed row's subject, with the entities whose rows named them.
    /// Their own feed and overview showed those rows.
    pub subjects:
        std::collections::HashMap<String, std::collections::HashSet<(EntityType, String)>>,
    /// Everyone who shares a team with a subject. Their team feed may show
    /// the rows, but they may never have seen the entities themselves.
    pub teammates: std::collections::HashSet<String>,
}

/// One activity: a principal did something to an entity at a time.
///
/// Flat — this is (nearly) the persisted row. Its invariants (valid
/// action-for-entity pairing, `subject = on_behalf_of ?? actor`,
/// deterministic id) are established at construction and sealed by
/// `#[readonly::make]`: outside this module the fields read with normal
/// syntax but cannot be written, and literal construction is impossible —
/// [`Activity::common`] and [`Activity::from_domain`] are the only doors.
#[readonly::make]
#[derive(Debug, Clone, PartialEq)]
pub struct Activity {
    /// Originating code-mode invocation; absent for non-agent and historical activity.
    pub agent_correlation_id: Option<Uuid>,
    /// SDK display verb, absent for non-agent and historical activity.
    pub agent_verb: Option<agent_correlation::AgentVerb>,
    /// Deterministic id: uuidv5 over (source event id, ordinal), so replays
    /// of the same broker event re-derive the same activity ids.
    pub id: Uuid,
    /// Who mechanically acted.
    pub actor: Actor<'static>,
    /// Whose activity this is: `on_behalf_of ?? actor`, resolved here at
    /// construction and never re-derived downstream.
    pub subject_id: String,
    /// The kind of entity acted on, in the soup item-type vocabulary.
    pub entity_type: EntityType,
    /// The entity acted on.
    pub entity_id: String,
    /// What they did.
    pub action: Action,
    /// When it happened, per the source event.
    pub occurred_at: DateTime<Utc>,
}

impl Activity {
    /// Retain a specific editor's invocation when one event contains multiple editors.
    /// A different invocation cannot inherit the event's display verb.
    pub fn with_agent_correlation(mut self, id: Option<Uuid>) -> Self {
        if self.agent_correlation_id != id {
            self.agent_verb = None;
        }
        self.agent_correlation_id = id;
        self
    }

    /// Builds an activity for a [`CommonAction`] from a resolved
    /// [`Attribution`].
    pub fn attributed(
        source_event_id: Uuid,
        ordinal: u32,
        attribution: Attribution,
        entity_type: EntityType,
        entity_id: impl Into<String>,
        action: CommonAction,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        Self::common(
            source_event_id,
            ordinal,
            attribution.actor(),
            attribution.on_behalf_of(),
            entity_type,
            entity_id,
            action,
            occurred_at,
        )
    }

    /// Builds an activity for a [`CommonAction`] — valid on every entity
    /// kind by definition, so any (kind, id) pairing is accepted.
    #[allow(clippy::too_many_arguments)]
    pub fn common(
        source_event_id: Uuid,
        ordinal: u32,
        actor: Actor<'static>,
        on_behalf_of: Option<MacroUserIdStr<'static>>,
        entity_type: EntityType,
        entity_id: impl Into<String>,
        action: CommonAction,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        Self::build(
            source_event_id,
            ordinal,
            actor,
            on_behalf_of,
            entity_type,
            entity_id.into(),
            action.into(),
            occurred_at,
        )
    }

    /// Builds an activity for an entity-exclusive action, reachable only
    /// through a domain-owned [`DomainActivity`] type.
    pub fn from_domain<A: DomainActivity>(
        source_event_id: Uuid,
        ordinal: u32,
        actor: Actor<'static>,
        on_behalf_of: Option<MacroUserIdStr<'static>>,
        entity: A,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        let entity_id = entity.entity_id().to_owned();
        Self::build(
            source_event_id,
            ordinal,
            actor,
            on_behalf_of,
            A::ENTITY_TYPE,
            entity_id,
            entity.into_action(),
            occurred_at,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        source_event_id: Uuid,
        ordinal: u32,
        actor: Actor<'static>,
        on_behalf_of: Option<MacroUserIdStr<'static>>,
        entity_type: EntityType,
        entity_id: String,
        action: Action,
        occurred_at: DateTime<Utc>,
    ) -> Self {
        let subject_id = on_behalf_of
            .map(|user| user.as_ref().to_owned())
            .unwrap_or_else(|| actor.as_ref().to_owned());
        Self {
            id: activity_id(source_event_id, ordinal),
            agent_correlation_id: agent_correlation::context::current(),
            agent_verb: agent_correlation::context::current_verb(),
            actor,
            subject_id,
            entity_type,
            entity_id,
            action,
            occurred_at,
        }
    }
}

/// Derives the deterministic id for the `ordinal`-th activity produced by the
/// broker event `source_event_id`.
pub fn activity_id(source_event_id: Uuid, ordinal: u32) -> Uuid {
    Uuid::new_v5(
        &ACTIVITY_ID_NAMESPACE,
        format!("{source_event_id}:{ordinal}").as_bytes(),
    )
}

/// `occurred_at` fallback for events whose metadata carries no timestamp:
/// broker event ids are uuidv7, whose embedded time is when the source
/// domain published. Replays keep the first stored value regardless
/// (activity inserts are `ON CONFLICT DO NOTHING`).
pub fn event_time(event_id: Uuid) -> DateTime<Utc> {
    event_id
        .get_timestamp()
        .and_then(|ts| {
            let (seconds, nanos) = ts.to_unix();
            DateTime::from_timestamp(i64::try_from(seconds).ok()?, nanos)
        })
        .unwrap_or_else(Utc::now)
}
