use async_graphql::{Enum, ID, Json, SimpleObject, Union};
use graphql_common::GraphqlEntityType;
use serde_json::Value;
use {activity_core::Action, activity_core::ActivityRecord, activity_core::RecordedAction};
use {
    activity_core::models::RecordMerge, activity_core::models::TimeLog,
    activity_core::models::TimeLogSource,
};

#[cfg(test)]
mod test;

/// One activity: a principal did something to an entity at a time.
///
/// Carries an entity *reference* only (`entityType`/`entityId`) — clients
/// resolve names and metadata from their normalized Soup cache.
#[derive(SimpleObject)]
pub struct GraphqlActivityEvent {
    /// The activity's stable identifier.
    pub id: ID,
    /// The principal that mechanically acted, as a prefix-parseable string
    /// (`macro|<email>` for users, `bot|<uuid>` for bots).
    pub actor_id: String,
    /// Whose activity this is: the delegating user when the actor acted on
    /// someone's behalf, otherwise the actor itself.
    pub subject_id: String,
    /// Originating code-mode invocation, when present.
    pub agent_correlation_id: Option<ID>,
    /// Display verb supplied by a validated code-mode invocation.
    pub agent_verb: Option<String>,
    /// The kind of entity acted on.
    pub entity_type: GraphqlEntityType,
    /// The entity acted on.
    pub entity_id: ID,
    /// What the principal did.
    pub action: GraphqlActivityAction,
    /// The stored action tag, for clients that do not need its typed payload.
    pub action_tag: String,
    /// When it happened, in RFC 3339 format.
    pub occurred_at: String,
}

impl From<ActivityRecord> for GraphqlActivityEvent {
    fn from(record: ActivityRecord) -> Self {
        let action_tag = match &record.action {
            RecordedAction::Known(action) => action.to_columns().0.to_owned(),
            RecordedAction::Unknown { tag, .. } => tag.clone(),
        };
        Self {
            id: ID(record.id.to_string()),
            actor_id: record.actor.as_ref().to_owned(),
            subject_id: record.subject_id,
            agent_correlation_id: record.agent_correlation_id.map(|id| ID(id.to_string())),
            agent_verb: record.agent_verb.map(|verb| verb.to_string()),
            entity_type: GraphqlEntityType::new(record.entity_type),
            entity_id: ID(record.entity_id),
            action: record.action.into(),
            action_tag,
            occurred_at: record.occurred_at.to_rfc3339(),
        }
    }
}

/// The typed activity-action vocabulary. One member per durable action, plus
/// [`GraphqlActivityUnknownAction`]: rows written by a newer deployment (or
/// with an undecodable payload) surface with their raw tag and payload
/// instead of failing the page.
#[derive(Union)]
pub enum GraphqlActivityAction {
    /// The entity was created.
    Created(GraphqlActivityCreated),
    /// The entity's content or metadata was edited.
    Edited(GraphqlActivityEdited),
    /// The entity was opened by its subject.
    Opened(GraphqlActivityOpened),
    /// The entity was soft-deleted.
    Deleted(GraphqlActivityDeleted),
    /// A message was sent in the entity (channel or chat).
    Messaged(GraphqlActivityMessaged),
    /// An email message was sent on the thread.
    Sent(GraphqlActivitySent),
    /// Someone submitted a response to the entity (form).
    Responded(GraphqlActivityResponded),
    /// A property value changed on the entity.
    PropertyChanged(GraphqlActivityPropertyChanged),
    /// A principal was added to the entity (channel membership).
    ParticipantAdded(GraphqlActivityParticipantAdded),
    /// A principal was removed from the entity (channel membership).
    ParticipantRemoved(GraphqlActivityParticipantRemoved),
    /// A call was started in the entity (channel).
    CallStarted(GraphqlActivityCallStarted),
    /// A task was added; references are resolved through authorized project history.
    TaskAdded(GraphqlActivityTaskAdded),
    /// A task was removed; references are resolved through authorized project history.
    TaskRemoved(GraphqlActivityTaskRemoved),
    /// Time was logged on the entity (a task).
    TimeLogged(GraphqlActivityTimeLogged),
    /// Other records were merged into the entity (a CRM company or person).
    RecordMerged(GraphqlActivityRecordMerged),
    /// An action outside this deployment's vocabulary, carried through raw.
    Unknown(GraphqlActivityUnknownAction),
}

/// Declares the payload-free union members: each needs a distinct object
/// type, and GraphQL objects need at least one field.
macro_rules! payload_free_action_objects {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Default, SimpleObject)]
        pub struct $name {
            /// this object has nothing as a field but we need at least 1 field
            nothing: bool,
        }
    )+};
}

payload_free_action_objects!(
    /// The entity was created.
    GraphqlActivityCreated,
    /// The entity's content or metadata was edited.
    GraphqlActivityEdited,
    /// The entity was opened by its subject.
    GraphqlActivityOpened,
    /// The entity was soft-deleted.
    GraphqlActivityDeleted,
    /// A message was sent in the entity.
    GraphqlActivityMessaged,
    /// An email message was sent on the thread.
    GraphqlActivitySent,
    /// Someone submitted a response to the entity.
    GraphqlActivityResponded,
    /// A task was added to a project.
    GraphqlActivityTaskAdded,
    /// A task was removed from a project.
    GraphqlActivityTaskRemoved,
);

/// A property value changed on the entity.
#[derive(SimpleObject)]
pub struct GraphqlActivityPropertyChanged {
    /// The property definition id.
    pub property: String,
    /// The previous value, when the source event carried it.
    pub from: Option<Json<Value>>,
    /// The new value. `null` means the value was cleared — or was literally
    /// set to JSON null; the wire cannot distinguish the two.
    pub to: Option<Json<Value>>,
}

/// Records were merged into the entity, which they now name.
#[derive(SimpleObject)]
pub struct GraphqlActivityRecordMerged {
    /// The records merged in, as they were named at the merge.
    pub merged: Vec<GraphqlActivityMergedRecord>,
    /// Team-visible values of the merged records that the entity's own
    /// values replaced. Private values are never recorded here.
    pub dropped: Vec<GraphqlActivityDroppedValue>,
}

/// A record merged into the entity.
#[derive(SimpleObject)]
pub struct GraphqlActivityMergedRecord {
    /// Its id, which now opens the entity.
    pub id: ID,
    /// Its name at the merge.
    pub name: Option<String>,
}

/// A value a merge dropped.
#[derive(SimpleObject)]
pub struct GraphqlActivityDroppedValue {
    /// The property definition id.
    pub property: String,
    /// The merged record that held it.
    pub record: ID,
    /// The value.
    pub value: Json<Value>,
}

impl From<RecordMerge> for GraphqlActivityRecordMerged {
    fn from(merge: RecordMerge) -> Self {
        Self {
            merged: merge
                .merged
                .into_iter()
                .map(|record| GraphqlActivityMergedRecord {
                    id: ID(record.id),
                    name: record.name,
                })
                .collect(),
            dropped: merge
                .dropped
                .into_iter()
                .map(|dropped| GraphqlActivityDroppedValue {
                    property: dropped.property,
                    record: ID(dropped.record),
                    value: Json(dropped.value),
                })
                .collect(),
        }
    }
}

/// A principal was added to the entity.
#[derive(SimpleObject)]
pub struct GraphqlActivityParticipantAdded {
    /// The added principal, as a prefix-parseable string.
    pub participant: String,
}

/// A principal was removed from the entity.
#[derive(SimpleObject)]
pub struct GraphqlActivityParticipantRemoved {
    /// The removed principal, as a prefix-parseable string.
    pub participant: String,
}

/// A call was started in the entity.
#[derive(SimpleObject)]
pub struct GraphqlActivityCallStarted {
    /// The started call.
    pub call_id: ID,
}

/// Time was logged on the entity (a task). The entry's note is never part of
/// activity.
#[derive(SimpleObject)]
pub struct GraphqlActivityTimeLogged {
    /// Whole minutes logged.
    pub minutes: i32,
    /// The day the time counts for, in `YYYY-MM-DD` form, as the person chose it.
    pub entry_date: String,
    /// How the time was logged.
    pub source: GraphqlActivityTimeLogSource,
}

/// How time was logged.
#[derive(Enum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphqlActivityTimeLogSource {
    /// Typed as a length.
    Manual,
    /// Saved by stopping a timer.
    Timer,
}

impl From<TimeLog> for GraphqlActivityTimeLogged {
    fn from(log: TimeLog) -> Self {
        Self {
            minutes: i32::try_from(log.minutes).unwrap_or(i32::MAX),
            entry_date: log.entry_date.to_string(),
            source: match log.source {
                TimeLogSource::Manual => GraphqlActivityTimeLogSource::Manual,
                TimeLogSource::Timer => GraphqlActivityTimeLogSource::Timer,
            },
        }
    }
}

/// An action this deployment's vocabulary doesn't know.
#[derive(SimpleObject)]
pub struct GraphqlActivityUnknownAction {
    /// The stored action tag.
    pub tag: String,
    /// The stored action payload, verbatim.
    pub payload: Option<Json<Value>>,
}

impl From<RecordedAction> for GraphqlActivityAction {
    fn from(action: RecordedAction) -> Self {
        match action {
            RecordedAction::Known(Action::Created) => Self::Created(Default::default()),
            RecordedAction::Known(Action::Edited) => Self::Edited(Default::default()),
            RecordedAction::Known(Action::Opened) => Self::Opened(Default::default()),
            RecordedAction::Known(Action::Deleted) => Self::Deleted(Default::default()),
            RecordedAction::Known(Action::Messaged) => Self::Messaged(Default::default()),
            RecordedAction::Known(Action::Sent) => Self::Sent(Default::default()),
            RecordedAction::Known(Action::Responded) => Self::Responded(Default::default()),
            RecordedAction::Known(Action::PropertyChanged(change)) => {
                Self::PropertyChanged(GraphqlActivityPropertyChanged {
                    property: change.property,
                    from: change.from.map(Json),
                    to: change.to.map(Json),
                })
            }
            RecordedAction::Known(Action::ParticipantAdded(change)) => {
                Self::ParticipantAdded(GraphqlActivityParticipantAdded {
                    participant: change.participant.as_ref().to_owned(),
                })
            }
            RecordedAction::Known(Action::ParticipantRemoved(change)) => {
                Self::ParticipantRemoved(GraphqlActivityParticipantRemoved {
                    participant: change.participant.as_ref().to_owned(),
                })
            }
            RecordedAction::Known(Action::CallStarted(start)) => {
                Self::CallStarted(GraphqlActivityCallStarted {
                    call_id: ID(start.call_id),
                })
            }
            RecordedAction::Known(Action::TaskAdded(_)) => Self::TaskAdded(Default::default()),
            RecordedAction::Known(Action::TaskRemoved(_)) => Self::TaskRemoved(Default::default()),
            RecordedAction::Known(Action::TimeLogged(log)) => Self::TimeLogged(log.into()),
            RecordedAction::Known(Action::RecordMerged(merge)) => Self::RecordMerged(merge.into()),
            RecordedAction::Known(
                action @ (Action::Renamed(_)
                | Action::AppearanceChanged(_)
                | Action::PictureChanged
                | Action::CallEnded(_)
                | Action::AccessRequested(_)
                | Action::AgentRequested(_)),
            ) => {
                let (tag, payload) = action.to_columns();
                Self::Unknown(GraphqlActivityUnknownAction {
                    tag: tag.to_owned(),
                    payload: payload.map(Json),
                })
            }
            RecordedAction::Unknown { tag, payload } => {
                Self::Unknown(GraphqlActivityUnknownAction {
                    tag,
                    payload: payload.map(Json),
                })
            }
        }
    }
}
