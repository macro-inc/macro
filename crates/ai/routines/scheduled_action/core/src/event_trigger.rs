//! Routine-owned event eligibility and exact selector matching.
//!
//! Adapters strip the broker envelope into [`IncomingEvent`]. Only explicitly
//! allowlisted human actions, inbound and labeled emails, call lifecycle events, task status
//! changes from GitHub pull requests and GitHub App deliveries become
//! [`EventReference`]s. GitHub deliveries can also be filtered on exact payload
//! values.

use activity_core::models::Actor;
use call_core::events::CallTopicEvent;
use channels_core::broker_events::ChannelTopicEvent;
use chrono::{DateTime, SubsecRound, Utc};
use chrono_tz::Tz;
use document_sub_type::DocumentSubType;
use documents_core::events::DocumentTopicEvent;
use email_core::events::EmailTopicEvent;
use github_core::broker::GithubWebhookTopicEvent;
use github_core::models::GithubWebhookReceived;
use jev_classifier_core::YesNoQuestion;
use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;
use messages_core::{
    events::{
        MessageAttachmentCreatedMetadata, MessageMentionedMetadata, MessagePatchedMetadata,
        MessagePostedMetadata,
    },
    models::MessageParent,
};
use properties_core::events::PropertyTopicEvent;
use properties_types::EntityType as PropertyEntityType;
use properties_types::service::property_change_source::PropertyChangeSource;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use system_properties_core::model::SystemPropertyKey;
use task_date_firings_core::models::TaskDateKind;
use utoipa::ToSchema;

use super::models::Schedule;

mod describe;
mod github_selector;
mod label_selector;
mod payload_match;
mod property_selector;

pub use github_selector::{GithubSelector, GithubSelectorError, GithubSelectorInput};
pub use label_selector::{LabelCountError, LabelSelector};
pub use payload_match::{
    PayloadConditionInput, PayloadConditions, PayloadMatchError, PayloadScalar,
};
pub use property_selector::{PropertyChange, PropertySelector, PropertyValuesError};

#[cfg(test)]
mod test;

/// Limits apply before deduplication, including repeated values.
pub const MAX_FILTERS: usize = 32;
pub const MAX_EVENTS_PER_FILTER: usize = 15;
pub const MAX_IDS_PER_FILTER: usize = 100;
pub const MAX_INBOXES_PER_FILTER: usize = 25;

/// A routine may run on one trigger or any of several schedules and Macro events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActionTrigger {
    Cron {
        schedule: Schedule,
        #[schema(value_type = String)]
        timezone: Tz,
    },
    Events {
        filters: EventFilters,
    },
    /// Fires once at `at`, or as soon as it is saved when `at` has passed.
    Once {
        #[serde(deserialize_with = "whole_seconds")]
        at: DateTime<Utc>,
    },
    Multiple {
        triggers: RoutineTriggers,
    },
}

/// An individual trigger in a routine's trigger list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RoutineTrigger {
    Cron {
        schedule: Schedule,
        #[schema(value_type = String)]
        timezone: Tz,
    },
    Events {
        filters: EventFilters,
    },
    /// Fires once at `at`, or as soon as it is saved when `at` has passed.
    Once {
        #[serde(deserialize_with = "whole_seconds")]
        at: DateTime<Utc>,
    },
}

/// Once times keep whole seconds: dispatch is precise to about a second, and
/// clients that edit a routine send its times back at that precision.
fn whole_seconds<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<DateTime<Utc>, D::Error> {
    Ok(DateTime::<Utc>::deserialize(deserializer)?.trunc_subsecs(0))
}

/// Bounded schedules and one combined set of event filters.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "Vec<RoutineTrigger>", into = "Vec<RoutineTrigger>")]
pub struct RoutineTriggers(Vec<RoutineTrigger>);

impl TryFrom<Vec<RoutineTrigger>> for RoutineTriggers {
    type Error = &'static str;

    fn try_from(triggers: Vec<RoutineTrigger>) -> Result<Self, Self::Error> {
        if triggers.is_empty() || triggers.len() > 16 {
            return Err("a routine needs between 1 and 16 triggers");
        }
        if triggers
            .iter()
            .filter(|t| matches!(t, RoutineTrigger::Events { .. }))
            .count()
            > 1
        {
            return Err("combine event selectors in one event trigger");
        }
        Ok(Self(triggers))
    }
}

impl RoutineTriggers {
    pub fn as_slice(&self) -> &[RoutineTrigger] {
        &self.0
    }
}

impl From<RoutineTriggers> for Vec<RoutineTrigger> {
    fn from(triggers: RoutineTriggers) -> Self {
        triggers.0
    }
}

impl ActionTrigger {
    /// This trigger for someone other than its owner: inboxes and email
    /// labels are the owner's own, so it watches every inbox and any label of
    /// whoever it is for.
    pub fn without_owners_mail(&self) -> Self {
        match self {
            Self::Events { filters } => Self::Events {
                filters: filters.without_owners_mail(),
            },
            Self::Multiple { triggers } => Self::Multiple {
                triggers: RoutineTriggers(
                    triggers
                        .0
                        .iter()
                        .map(|trigger| match trigger {
                            RoutineTrigger::Events { filters } => RoutineTrigger::Events {
                                filters: filters.without_owners_mail(),
                            },
                            other => other.clone(),
                        })
                        .collect(),
                ),
            },
            other => other.clone(),
        }
    }

    pub fn event_filters(&self) -> Option<&EventFilters> {
        match self {
            Self::Events { filters } => Some(filters),
            Self::Multiple { triggers } => triggers.0.iter().find_map(|trigger| match trigger {
                RoutineTrigger::Events { filters } => Some(filters),
                _ => None,
            }),
            _ => None,
        }
    }

    pub fn has_schedule(&self) -> bool {
        match self {
            Self::Cron { .. } | Self::Once { .. } => true,
            Self::Multiple { triggers } => triggers
                .0
                .iter()
                .any(|t| matches!(t, RoutineTrigger::Cron { .. } | RoutineTrigger::Once { .. })),
            Self::Events { .. } => false,
        }
    }

    /// Every time a once trigger names.
    pub fn once_times(&self) -> Vec<DateTime<Utc>> {
        match self {
            Self::Once { at } => vec![*at],
            Self::Multiple { triggers } => triggers
                .0
                .iter()
                .filter_map(|trigger| match trigger {
                    RoutineTrigger::Once { at } => Some(*at),
                    _ => None,
                })
                .collect(),
            Self::Cron { .. } | Self::Events { .. } => Vec::new(),
        }
    }

    /// The first upcoming firing across all schedules. Simultaneous firings
    /// run once. A once trigger counts only while its time is still ahead.
    pub fn next_run_after(&self, after: DateTime<Utc>) -> Option<DateTime<Utc>> {
        let next = |schedule: &Schedule, timezone: Tz| {
            schedule
                .as_cron()
                .after(&after.with_timezone(&timezone))
                .next()
                .map(|time| time.with_timezone(&Utc))
        };
        let once = |at: DateTime<Utc>| (at > after).then_some(at);
        match self {
            Self::Cron { schedule, timezone } => next(schedule, *timezone),
            Self::Once { at } => once(*at),
            Self::Multiple { triggers } => triggers
                .0
                .iter()
                .filter_map(|trigger| match trigger {
                    RoutineTrigger::Cron { schedule, timezone } => next(schedule, *timezone),
                    RoutineTrigger::Once { at } => once(*at),
                    RoutineTrigger::Events { .. } => None,
                })
                .min(),
            Self::Events { .. } => None,
        }
    }

    /// The first firing of this trigger as saved at `now`. A once time that
    /// has already passed is due at once, unless `fired` says it already ran.
    pub fn first_run_at(
        &self,
        now: DateTime<Utc>,
        fired: impl Fn(DateTime<Utc>) -> bool,
    ) -> Option<DateTime<Utc>> {
        let overdue = self
            .once_times()
            .into_iter()
            .filter(|at| *at <= now && !fired(*at))
            .min();
        overdue.or_else(|| self.next_run_after(now))
    }
}

/// Closed allowlist: unknown names, deletions and ambiguous attribution are not
/// selectors. Adding a broker variant does not automatically enable routines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
pub enum EventName {
    #[serde(rename = "document.created")]
    DocumentCreated,
    #[serde(rename = "document.updated")]
    DocumentUpdated,
    #[serde(rename = "document.deleted")]
    DocumentDeleted,
    #[serde(rename = "task.created")]
    TaskCreated,
    #[serde(rename = "task.status_changed")]
    TaskStatusChanged,
    #[serde(rename = "task.priority_changed")]
    TaskPriorityChanged,
    #[serde(rename = "task.property_changed")]
    TaskPropertyChanged,
    /// A task's due date arrived: its due time, or 9:00 on its due day in its
    /// owner's time zone when it has no time.
    #[serde(rename = "task.due")]
    TaskDue,
    /// A task's start date arrived, the same way. Not its status: moving a
    /// task to In Progress is `task.status_changed`.
    #[serde(rename = "task.starting")]
    TaskStarting,
    #[serde(rename = "email.message_received")]
    EmailMessageReceived,
    /// A thread gains a Gmail label or Outlook category someone made, as mail
    /// arrives with it or later.
    #[serde(rename = "email.labeled")]
    EmailLabeled,
    #[serde(rename = "channel.created")]
    ChannelCreated,
    #[serde(rename = "channel.message_posted")]
    ChannelMessagePosted,
    #[serde(rename = "channel.mentioned")]
    ChannelMentioned,
    #[serde(rename = "channel.message_patched")]
    ChannelMessagePatched,
    #[serde(rename = "channel.message_attachment_created")]
    ChannelMessageAttachmentCreated,
    #[serde(rename = "call.started")]
    CallStarted,
    #[serde(rename = "call.ended")]
    CallEnded,
    /// A delivery from Macro's GitHub App; the filter's `github` selector narrows it.
    #[serde(rename = "github")]
    Github,
}

impl EventName {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DocumentCreated => "document.created",
            Self::DocumentUpdated => "document.updated",
            Self::DocumentDeleted => "document.deleted",
            Self::TaskCreated => "task.created",
            Self::TaskStatusChanged => "task.status_changed",
            Self::TaskPriorityChanged => "task.priority_changed",
            Self::TaskPropertyChanged => "task.property_changed",
            Self::TaskDue => "task.due",
            Self::TaskStarting => "task.starting",
            Self::EmailMessageReceived => "email.message_received",
            Self::EmailLabeled => "email.labeled",
            Self::ChannelCreated => "channel.created",
            Self::ChannelMessagePosted => "channel.message_posted",
            Self::ChannelMentioned => "channel.mentioned",
            Self::ChannelMessagePatched => "channel.message_patched",
            Self::ChannelMessageAttachmentCreated => "channel.message_attachment_created",
            Self::CallStarted => "call.started",
            Self::CallEnded => "call.ended",
            Self::Github => "github",
        }
    }

    pub const fn entity_type(self) -> EventEntityType {
        match self {
            Self::DocumentCreated
            | Self::DocumentUpdated
            | Self::DocumentDeleted
            | Self::TaskCreated
            | Self::TaskStatusChanged
            | Self::TaskPriorityChanged
            | Self::TaskPropertyChanged
            | Self::TaskDue
            | Self::TaskStarting => EventEntityType::Document,
            Self::EmailMessageReceived | Self::EmailLabeled => EventEntityType::EmailThread,
            Self::CallStarted | Self::CallEnded => EventEntityType::Call,
            Self::ChannelCreated
            | Self::ChannelMessagePosted
            | Self::ChannelMentioned
            | Self::ChannelMessagePatched
            | Self::ChannelMessageAttachmentCreated => EventEntityType::Channel,
            Self::Github => EventEntityType::GithubInstallation,
        }
    }

    /// Events from outside Macro: they carry their payload, take a payload
    /// match, and stand alone in their filter.
    const fn is_external(self) -> bool {
        matches!(self, Self::Github)
    }

    const fn has_message(self) -> bool {
        matches!(
            self,
            Self::ChannelMessagePosted
                | Self::ChannelMentioned
                | Self::ChannelMessagePatched
                | Self::ChannelMessageAttachmentCreated
                | Self::EmailMessageReceived
        )
    }

    /// A label is seen on a message, or put on a whole thread in Macro.
    const fn may_have_message(self) -> bool {
        matches!(self, Self::EmailLabeled)
    }

    /// Events that report labels a thread gained.
    const fn takes_labels(self) -> bool {
        matches!(self, Self::EmailMessageReceived | Self::EmailLabeled)
    }

    /// A task's date arriving, which the task date timer reports.
    pub const fn is_task_date(self) -> bool {
        matches!(self, Self::TaskDue | Self::TaskStarting)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum EventEntityType {
    Document,
    Channel,
    EmailThread,
    Call,
    /// The GitHub App installation a delivery came through.
    GithubInstallation,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FilterValidationError {
    #[error("expected between 1 and 32 filters")]
    FilterCount,
    #[error("expected between 1 and 15 event names per filter")]
    EventCount,
    #[error("expected at most 100 entity IDs per filter")]
    IdCount,
    #[error("github needs a filter of its own, without ids")]
    ExternalEventMix,
    #[error("a github filter needs a github selector, and only it takes one")]
    GithubSelector,
    #[error("only github filters take a payload match")]
    PayloadMatch,
    #[error("a property selector needs task property change events that report its property")]
    PropertyEvents,
    #[error(
        "an inbox filter is only for email.message_received or email.labeled, alone in its filter"
    )]
    InboxEvents,
    #[error("expected at most {max} inboxes per filter", max = MAX_INBOXES_PER_FILTER)]
    InboxCount,
    #[error("a label selector needs a filter of email.labeled alone")]
    LabelEvents,
    #[error(transparent)]
    Labels(#[from] LabelCountError),
    #[error(transparent)]
    PropertyValues(#[from] PropertyValuesError),
    #[error(transparent)]
    Github(#[from] GithubSelectorError),
    #[error(transparent)]
    Payload(#[from] PayloadMatchError),
}

/// An event name AND an entity ID must match within the same filter. A
/// condition further requires the event's content to answer it with yes.
///
/// `github` comes from outside Macro and carries its payload: it stands
/// alone in its filter, takes no ids, and may require
/// exact payload values with `match`. A `github` filter narrows deliveries
/// with its `github` selector.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "FilterInput")]
pub struct EventFilter {
    events: Vec<EventName>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Vec<String>>)]
    ids: Option<Vec<Uuid>>,
    /// Which GitHub deliveries match; required for, and only for, `github`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<GithubSelectorInput>)]
    github: Option<GithubSelector>,
    /// Exact tests on the payload, all of which must pass.
    #[serde(rename = "match", skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Vec<PayloadConditionInput>>)]
    payload: Option<PayloadConditions>,
    /// The task property that must have changed, and the values it must gain.
    #[serde(skip_serializing_if = "Option::is_none")]
    property: Option<PropertySelector>,
    /// The inboxes (email link ids) whose new or labeled mail starts the
    /// routine. Absent: every inbox the owner reads, their own and those
    /// delegated to them.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Vec<String>>)]
    inboxes: Option<Vec<Uuid>>,
    /// Email labels, one of which the thread must gain: their row ids. Any
    /// label when absent. Only for `email.labeled`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<Vec<String>>)]
    labels: Option<LabelSelector>,
    /// Yes/no question about the triggering content, e.g. "Is this email an
    /// invoice?". The routine runs only when the answer is yes.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(value_type = Option<String>, max_length = 500)]
    condition: Option<YesNoQuestion>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FilterInput {
    events: Vec<EventName>,
    #[serde(default)]
    ids: Option<Vec<Uuid>>,
    #[serde(default)]
    github: Option<GithubSelector>,
    #[serde(default, rename = "match")]
    payload: Option<PayloadConditions>,
    #[serde(default)]
    property: Option<PropertySelector>,
    #[serde(default)]
    inboxes: Option<Vec<Uuid>>,
    #[serde(default)]
    labels: Option<LabelSelector>,
    #[serde(default)]
    condition: Option<YesNoQuestion>,
}

impl TryFrom<FilterInput> for EventFilter {
    type Error = FilterValidationError;

    fn try_from(input: FilterInput) -> Result<Self, Self::Error> {
        Self::new(input.events, input.ids)?
            .with_condition(input.condition)
            .with_property(input.property)?
            .with_inboxes(input.inboxes)?
            .with_labels(input.labels)?
            .with_external(input.github, input.payload)
    }
}

impl EventFilter {
    pub fn new(
        mut events: Vec<EventName>,
        mut ids: Option<Vec<Uuid>>,
    ) -> Result<Self, FilterValidationError> {
        if events.is_empty() || events.len() > MAX_EVENTS_PER_FILTER {
            return Err(FilterValidationError::EventCount);
        }
        if ids
            .as_ref()
            .is_some_and(|ids| ids.len() > MAX_IDS_PER_FILTER)
        {
            return Err(FilterValidationError::IdCount);
        }
        if events.iter().any(|name| name.is_external()) && (events.len() > 1 || ids.is_some()) {
            return Err(FilterValidationError::ExternalEventMix);
        }
        events.sort_unstable();
        events.dedup();
        if let Some(ids) = &mut ids {
            ids.sort_unstable();
            ids.dedup();
        }
        Ok(Self {
            events,
            ids,
            github: None,
            payload: None,
            property: None,
            inboxes: None,
            labels: None,
            condition: None,
        })
    }

    pub fn with_condition(mut self, condition: Option<YesNoQuestion>) -> Self {
        self.condition = condition;
        self
    }

    /// Narrow task property change events to one property and its new values.
    pub fn with_property(
        mut self,
        property: Option<PropertySelector>,
    ) -> Result<Self, FilterValidationError> {
        let Some(property) = property else {
            self.property = None;
            return Ok(self);
        };
        let reporting_event = task_property_event_name(Some(property.definition_id()));
        let reported = self
            .events
            .iter()
            .all(|name| *name == reporting_event || *name == EventName::TaskPropertyChanged);
        if !reported {
            return Err(FilterValidationError::PropertyEvents);
        }
        self.property = Some(property.canonicalized()?);
        Ok(self)
    }

    /// Narrow new or labeled mail to some of the owner's inboxes. None or
    /// empty is every inbox. Which inboxes are the owner's is checked when the routine is saved.
    pub fn with_inboxes(
        mut self,
        inboxes: Option<Vec<Uuid>>,
    ) -> Result<Self, FilterValidationError> {
        let Some(mut inboxes) = inboxes.filter(|inboxes| !inboxes.is_empty()) else {
            self.inboxes = None;
            return Ok(self);
        };
        if self.events != [EventName::EmailMessageReceived]
            && self.events != [EventName::EmailLabeled]
        {
            return Err(FilterValidationError::InboxEvents);
        }
        if inboxes.len() > MAX_INBOXES_PER_FILTER {
            return Err(FilterValidationError::InboxCount);
        }
        inboxes.sort_unstable();
        inboxes.dedup();
        self.inboxes = Some(inboxes);
        Ok(self)
    }

    /// Narrow `email.labeled` to threads gaining one of these labels.
    pub fn with_labels(
        mut self,
        labels: Option<LabelSelector>,
    ) -> Result<Self, FilterValidationError> {
        if labels.is_some() && self.events != [EventName::EmailLabeled] {
            return Err(FilterValidationError::LabelEvents);
        }
        self.labels = labels;
        Ok(self)
    }

    /// Attach the GitHub selector and payload match an external filter takes.
    pub fn with_external(
        mut self,
        github: Option<GithubSelector>,
        payload: Option<PayloadConditions>,
    ) -> Result<Self, FilterValidationError> {
        let is_github = self.events == [EventName::Github];
        if is_github != github.is_some() {
            return Err(FilterValidationError::GithubSelector);
        }
        if payload.is_some() && !self.events.iter().any(|name| name.is_external()) {
            return Err(FilterValidationError::PayloadMatch);
        }
        self.github = github;
        self.payload = payload;
        Ok(self)
    }

    pub fn events(&self) -> &[EventName] {
        &self.events
    }

    /// `None` matches every ID; `Some([])` matches nothing.
    pub fn ids(&self) -> Option<&[Uuid]> {
        self.ids.as_deref()
    }

    pub fn github(&self) -> Option<&GithubSelector> {
        self.github.as_ref()
    }

    pub fn payload(&self) -> Option<&PayloadConditions> {
        self.payload.as_ref()
    }

    pub fn property(&self) -> Option<&PropertySelector> {
        self.property.as_ref()
    }

    /// `None` watches every inbox the owner reads.
    pub fn inboxes(&self) -> Option<&[Uuid]> {
        self.inboxes.as_deref()
    }

    pub fn labels(&self) -> Option<&LabelSelector> {
        self.labels.as_ref()
    }

    pub fn condition(&self) -> Option<&YesNoQuestion> {
        self.condition.as_ref()
    }

    pub fn accepts(&self, event: &EventReference) -> bool {
        let named = self.events.contains(&event.event_name)
            || event
                .general_event()
                .is_some_and(|general| self.events.contains(&general));
        named
            && match &event.source {
                EventSource::Entity {
                    entity_id,
                    property_change,
                    inbox,
                    labels_gained,
                    ..
                } => {
                    // Received mail always carries its inbox at admission. A
                    // stored run doesn't unless a label filter took it
                    // (`run_event`): admission checked it, and a changed
                    // filter supersedes the run by revision.
                    self.ids.as_ref().is_none_or(|ids| ids.contains(entity_id))
                        && self.inboxes.as_ref().is_none_or(|inboxes| {
                            inbox.is_none_or(|inbox| inboxes.contains(&inbox))
                        })
                        && self
                            .property
                            .as_ref()
                            .is_none_or(|selector| selector.accepts(property_change.as_ref()))
                        && self
                            .labels
                            .as_ref()
                            .is_none_or(|selector| selector.accepts(labels_gained))
                }
                EventSource::Github(delivery) => {
                    self.github
                        .as_ref()
                        .is_some_and(|selector| selector.accepts(delivery))
                        && self.payload_accepts(delivery.payload.as_ref())
                }
            }
    }

    fn payload_accepts(&self, payload: Option<&Value>) -> bool {
        self.payload
            .as_ref()
            .is_none_or(|conditions| conditions.matches(payload))
    }
}

/// Bounded nonempty OR of filters, canonicalized to remove duplicates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(try_from = "Vec<EventFilter>", into = "Vec<EventFilter>")]
pub struct EventFilters(Vec<EventFilter>);

impl TryFrom<Vec<EventFilter>> for EventFilters {
    type Error = FilterValidationError;

    fn try_from(mut filters: Vec<EventFilter>) -> Result<Self, Self::Error> {
        if filters.is_empty() || filters.len() > MAX_FILTERS {
            return Err(FilterValidationError::FilterCount);
        }
        filters.sort_unstable();
        filters.dedup();
        Ok(Self(filters))
    }
}

impl From<EventFilters> for Vec<EventFilter> {
    fn from(filters: EventFilters) -> Self {
        filters.0
    }
}

impl EventFilters {
    pub fn as_slice(&self) -> &[EventFilter] {
        &self.0
    }

    /// Publication time comes only from the UUIDv7, never ingestion or metadata
    /// timestamps. The activation boundary is inclusive.
    pub fn matches(&self, event: &EventReference, activated_at: DateTime<Utc>) -> bool {
        event.published_at() >= activated_at && self.0.iter().any(|filter| filter.accepts(event))
    }

    /// Whether only the inboxes these filters pick turn `event` away: the same
    /// filters watching every inbox would take it.
    pub fn turn_away_only_for_inbox(
        &self,
        event: &EventReference,
        activated_at: DateTime<Utc>,
    ) -> bool {
        self.0.iter().any(|filter| filter.inboxes.is_some())
            && !self.matches(event, activated_at)
            && self.without_inboxes().matches(event, activated_at)
    }

    pub fn has_conditions(&self) -> bool {
        self.0.iter().any(|filter| filter.condition.is_some())
    }

    /// The same filters watching every inbox. Two that differed only in their
    /// inboxes become one.
    fn without_inboxes(&self) -> Self {
        self.cleared(|filter| filter.inboxes = None)
    }

    /// The same filters watching every inbox and any email label.
    fn without_owners_mail(&self) -> Self {
        self.cleared(|filter| {
            filter.inboxes = None;
            filter.labels = None;
        })
    }

    fn cleared(&self, clear: impl Fn(&mut EventFilter)) -> Self {
        let mut filters: Vec<EventFilter> = self
            .0
            .iter()
            .cloned()
            .map(|mut filter| {
                clear(&mut filter);
                filter
            })
            .collect();
        filters.sort_unstable();
        filters.dedup();
        Self(filters)
    }

    /// What a run of this routine keeps of `event`: only routines that test
    /// property changes keep them, so older replicas can still read every
    /// other run. Only a run a label filter took keeps the gained labels and
    /// the inbox, so every replica reads every run of a routine without label
    /// filters. Mail that arrived labeled starts a label routine's run as a
    /// label event.
    pub fn run_event(&self, event: &EventReference) -> EventReference {
        let mut kept = event.clone();
        let by_name = self
            .0
            .iter()
            .any(|filter| filter.events.contains(&event.event_name) && filter.accepts(event));
        if !by_name && event.general_event() == Some(EventName::EmailLabeled) {
            kept.event_name = EventName::EmailLabeled;
        }
        // Read while the event still has its inbox, which the run drops.
        let label_filter_took_it = self.0.iter().any(|filter| {
            filter.events.contains(&EventName::EmailLabeled) && filter.accepts(event)
        });
        if let EventSource::Entity {
            property_change,
            inbox,
            labels_gained,
            ..
        } = &mut kept.source
        {
            if !self.0.iter().any(|filter| filter.property.is_some()) {
                *property_change = None;
            }
            // A run a label filter took keeps them and the mail's inbox,
            // whatever it is named, so dispatch weighs exactly the filters
            // that took the event: a received-mail run its label filter alone
            // admits takes on no receipt condition, and a filter for another
            // inbox applies none of its own. Other runs drop both, so code from
            // before them, which can't read a run that keeps them, still reads
            // every run of a routine without label filters.
            if !label_filter_took_it {
                labels_gained.clear();
                *inbox = None;
            }
        }
        kept
    }

    pub fn watches_email_labels(&self) -> bool {
        self.0
            .iter()
            .any(|filter| filter.events.contains(&EventName::EmailLabeled))
    }

    pub fn watches_task_dates(&self) -> bool {
        self.0
            .iter()
            .any(|filter| filter.events.iter().any(|name| name.is_task_date()))
    }

    pub fn watches_github(&self) -> bool {
        self.0
            .iter()
            .any(|filter| filter.events.contains(&EventName::Github))
    }

    /// What a matching event must satisfy before its run starts. A matching
    /// filter without a condition runs unconditionally; otherwise any one of
    /// the matching filters' conditions is enough.
    pub fn condition_requirement(&self, event: &EventReference) -> ConditionRequirement {
        let mut conditions = Vec::new();
        for filter in self.0.iter().filter(|filter| filter.accepts(event)) {
            match &filter.condition {
                None => return ConditionRequirement::Unconditional,
                Some(condition) => conditions.push(condition.clone()),
            }
        }
        conditions.sort_unstable();
        conditions.dedup();
        if conditions.is_empty() {
            ConditionRequirement::Unconditional
        } else {
            ConditionRequirement::AnyOf(conditions)
        }
    }
}

/// Conditions an event must meet before a matching routine runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConditionRequirement {
    Unconditional,
    /// Distinct, nonempty; one yes is enough.
    AnyOf(Vec<YesNoQuestion>),
}

/// A verified RFC UUIDv7 whose embedded publication timestamp is representable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "Uuid", into = "Uuid")]
pub struct EventId(Uuid);

impl TryFrom<Uuid> for EventId {
    type Error = EventRejection;

    fn try_from(id: Uuid) -> Result<Self, Self::Error> {
        // Check the RFC variant as well as the version nibble.
        if id.get_version_num() != 7 || id.as_bytes()[8] & 0xc0 != 0x80 {
            return Err(EventRejection::InvalidIdentity);
        }
        let timestamp = id.get_timestamp().ok_or(EventRejection::InvalidIdentity)?;
        let (seconds, nanos) = timestamp.to_unix();
        let seconds = i64::try_from(seconds).map_err(|_| EventRejection::InvalidIdentity)?;
        DateTime::<Utc>::from_timestamp(seconds, nanos).ok_or(EventRejection::InvalidIdentity)?;
        Ok(Self(id))
    }
}

impl From<EventId> for Uuid {
    fn from(id: EventId) -> Self {
        id.0
    }
}

impl EventId {
    pub fn as_uuid(self) -> Uuid {
        self.0
    }

    pub fn published_at(self) -> DateTime<Utc> {
        let (seconds, nanos) = self.0.get_timestamp().expect("validated UUIDv7").to_unix();
        DateTime::from_timestamp(seconds as i64, nanos).expect("validated publication timestamp")
    }
}

/// Durable context. A Macro event keeps no content, owner or full envelope:
/// dispatch reads its content again, as the routine's owner. Its only actor is
/// the GitHub account in a change source, which nothing else records. An
/// external delivery has nothing to read again, so it keeps its payload.
/// The entity kind and publication timestamp derive from the name and event ID.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "EventReferenceInput", into = "EventReferenceInput")]
pub struct EventReference {
    event_id: EventId,
    event_name: EventName,
    source: EventSource,
}

/// What an event is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventSource {
    /// A Macro entity, the message the event concerns, what outside Macro
    /// changed it, and the email labels its thread gained.
    Entity {
        entity_id: Uuid,
        message_id: Option<Uuid>,
        change_source: Option<PropertyChangeSource>,
        property_change: Option<PropertyChange>,
        /// The inbox (email link) received mail arrived in. Admission only:
        /// a stored event never keeps it, so a run read back has none.
        inbox: Option<Uuid>,
        labels_gained: Vec<Uuid>,
    },
    /// A delivery from Macro's GitHub App. Boxed: it carries its payload.
    Github(Box<GithubWebhookReceived>),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EventReferenceInput {
    event_id: EventId,
    event_name: EventName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    entity_id: Option<Uuid>,
    /// Always written for Macro events, which predate external ones.
    #[serde(default, skip_serializing_if = "skip_message_id")]
    message_id: Option<Option<Uuid>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    github: Option<Box<GithubWebhookReceived>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    change_source: Option<PropertyChangeSource>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    property_change: Option<PropertyChange>,
    /// Label row ids only, never names.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    labels_gained: Vec<Uuid>,
    /// The mail's inbox, kept only beside `labels_gained`: code from before
    /// both can't read a run that keeps them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inbox: Option<Uuid>,
}

fn skip_message_id(message_id: &Option<Option<Uuid>>) -> bool {
    message_id.is_none()
}

impl TryFrom<EventReferenceInput> for EventReference {
    type Error = EventRejection;

    fn try_from(input: EventReferenceInput) -> Result<Self, Self::Error> {
        let name = input.event_name;
        let source = match (input.entity_id, input.github) {
            (Some(entity_id), None) if !name.is_external() => {
                let message_id = input.message_id.flatten();
                if !name.may_have_message() && name.has_message() != message_id.is_some() {
                    return Err(EventRejection::InvalidContext);
                }
                let labels_needed = name == EventName::EmailLabeled;
                if (!name.takes_labels() && !input.labels_gained.is_empty())
                    || (labels_needed && input.labels_gained.is_empty())
                    || (input.inbox.is_some() && input.labels_gained.is_empty())
                {
                    return Err(EventRejection::InvalidContext);
                }
                EventSource::Entity {
                    entity_id,
                    message_id,
                    change_source: input.change_source,
                    property_change: input.property_change,
                    inbox: input.inbox,
                    labels_gained: input.labels_gained,
                }
            }
            (None, Some(delivery))
                if name == EventName::Github
                    && input.change_source.is_none()
                    && input.property_change.is_none()
                    && input.labels_gained.is_empty() =>
            {
                EventSource::Github(delivery)
            }
            _ => return Err(EventRejection::InvalidContext),
        };
        Ok(Self {
            event_id: input.event_id,
            event_name: name,
            source,
        })
    }
}

impl From<EventReference> for EventReferenceInput {
    fn from(event: EventReference) -> Self {
        let mut input = Self {
            event_id: event.event_id,
            event_name: event.event_name,
            entity_id: None,
            message_id: None,
            github: None,
            change_source: None,
            property_change: None,
            labels_gained: Vec::new(),
            inbox: None,
        };
        match event.source {
            // The inbox is for admission, and for dispatch of a run a label
            // filter took; any other stored event never keeps it.
            EventSource::Entity {
                entity_id,
                message_id,
                change_source,
                property_change,
                inbox,
                labels_gained,
            } => {
                input.entity_id = Some(entity_id);
                input.message_id = Some(message_id);
                input.change_source = change_source;
                input.property_change = property_change;
                input.inbox = inbox.filter(|_| !labels_gained.is_empty());
                input.labels_gained = labels_gained;
            }
            EventSource::Github(delivery) => input.github = Some(delivery),
        }
        input
    }
}

impl EventReference {
    pub fn event_id(&self) -> EventId {
        self.event_id
    }
    pub fn event_name(&self) -> EventName {
        self.event_name
    }
    pub fn entity_type(&self) -> EventEntityType {
        self.event_name.entity_type()
    }
    pub fn source(&self) -> &EventSource {
        &self.source
    }
    /// The Macro entity the event is about; None for external deliveries.
    pub fn entity_id(&self) -> Option<Uuid> {
        match self.source {
            EventSource::Entity { entity_id, .. } => Some(entity_id),
            EventSource::Github(_) => None,
        }
    }
    pub fn message_id(&self) -> Option<Uuid> {
        match self.source {
            EventSource::Entity { message_id, .. } => message_id,
            EventSource::Github(_) => None,
        }
    }
    pub fn change_source(&self) -> Option<&PropertyChangeSource> {
        match &self.source {
            EventSource::Entity { change_source, .. } => change_source.as_ref(),
            EventSource::Github(_) => None,
        }
    }
    pub fn published_at(&self) -> DateTime<Utc> {
        self.event_id.published_at()
    }
    /// Row ids of the email labels the event's thread gained.
    pub fn labels_gained(&self) -> &[Uuid] {
        match &self.source {
            EventSource::Entity { labels_gained, .. } => labels_gained,
            EventSource::Github(_) => &[],
        }
    }
    /// The same event without the labels its thread gained. It keeps its
    /// inbox, so filters that pick inboxes still judge it by its own.
    pub fn without_labels(&self) -> Self {
        let mut event = self.clone();
        if let EventSource::Entity { labels_gained, .. } = &mut event.source {
            labels_gained.clear();
        }
        event
    }
    /// The other name a filter may watch this event by. Status and priority
    /// changes also match any-property selectors, and mail that arrives
    /// labeled matches label routines. The original event ID still
    /// deduplicates routines that watch both names.
    pub fn general_event(&self) -> Option<EventName> {
        match self.event_name {
            EventName::TaskStatusChanged | EventName::TaskPriorityChanged => {
                Some(EventName::TaskPropertyChanged)
            }
            EventName::EmailMessageReceived if !self.labels_gained().is_empty() => {
                Some(EventName::EmailLabeled)
            }
            _ => None,
        }
    }
}

/// Domain event payloads only; no broker keys, offsets, messages or clients.
#[derive(Debug, Clone)]
pub enum EventPayload {
    Document(DocumentTopicEvent),
    Channel(ChannelTopicEvent),
    Message(MessageFact),
    Property(PropertyTopicEvent),
    Email(EmailTopicEvent),
    Call(CallTopicEvent),
    Github(GithubWebhookTopicEvent),
    /// A task date arriving, from the task date timer.
    TaskDate(TaskDateArrived),
}

/// A task's due or start date arrived.
#[derive(Debug, Clone, Copy)]
pub struct TaskDateArrived {
    pub task_id: Uuid,
    pub kind: TaskDateKind,
}

/// The message facts routines can trigger on, from `macro.messages`. Anything
/// else on that topic arrives as [`MessageFact::Other`] and never triggers.
#[derive(Debug, Clone)]
pub enum MessageFact {
    Posted(MessagePostedMetadata),
    Mentioned(MessageMentionedMetadata),
    Patched(MessagePatchedMetadata),
    AttachmentCreated(MessageAttachmentCreatedMetadata),
    Other,
}

/// Routines trigger on channel conversations only; other parents never match.
fn channel_parent(parent: &MessageParent) -> Result<Uuid, EventRejection> {
    match parent {
        MessageParent::Channel(id) => Ok(*id),
        _ => Err(EventRejection::UnsupportedEvent),
    }
}

#[derive(Debug, Clone)]
pub struct IncomingEvent {
    pub event_id: Uuid,
    pub schema_version: u8,
    /// The routine whose run wrote this, from the signed token behind the
    /// write; set even when the routine wrote as its owner.
    pub routine_id: Option<Uuid>,
    /// The routine run that caused this event and the chain that led to it,
    /// from the envelope; absent for a person's change, the clock, outside
    /// sources and producers older than the stamp.
    pub cascade: Option<agent_attribution::Cascade>,
    /// The code-mode invocation that made the change, from the envelope.
    pub agent_correlation_id: Option<Uuid>,
    pub payload: EventPayload,
}

/// Permanent rejection: consumers may advance after recording this disposition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EventRejection {
    #[error("unsupported event schema")]
    UnsupportedSchema,
    #[error("unsupported event name")]
    UnsupportedEvent,
    #[error("event is not attributed to a Macro account")]
    UnsafeAttribution,
    #[error("event identity is not a verifiable UUIDv7")]
    InvalidIdentity,
    #[error("invalid entity UUID")]
    InvalidEntityId,
    #[error("event context does not match its event name")]
    InvalidContext,
}

/// A Macro account wrote it: a person, or an agent or bot. Guests and call
/// participants are not Macro accounts and never start routines.
fn macro_author(actor: &Actor<'static>) -> Result<(), EventRejection> {
    if actor.as_user().is_some() || actor.as_bot().is_some() {
        Ok(())
    } else {
        Err(EventRejection::UnsafeAttribution)
    }
}

/// A document or property change's author, else the user it falls back to
/// (`actor_user_id`, from producers that predate `actor`), else the person an
/// agent made it for. A change attributed to no one starts nothing.
fn document_actor(
    actor: Option<&Actor<'static>>,
    fallback: Option<&MacroUserIdStr<'static>>,
    on_behalf_of: Option<&MacroUserIdStr<'static>>,
) -> Result<(), EventRejection> {
    match actor {
        Some(actor) => macro_author(actor),
        None if fallback.is_some() || on_behalf_of.is_some() => Ok(()),
        None => Err(EventRejection::UnsafeAttribution),
    }
}

/// The person an agent's or bot's post was for, when it names one.
fn bot_invoker<'a>(sender: &Actor<'static>, triggered_by: Option<&'a str>) -> Option<&'a str> {
    sender.as_bot().and(triggered_by)
}

impl IncomingEvent {
    /// Mentions belong to the mentioned user, inbound and labeled mail to its
    /// inbox owner, a started call to who created it, and an ended call to who
    /// joined it. Admission also gives an inbox's mail to the people it is
    /// delegated to (`mail_inbox`). Entity access is checked separately at admission
    /// and dispatch. These audience restrictions never turn an event into an
    /// access grant.
    pub fn is_for_owner(&self, owner: &MacroUserIdStr<'static>) -> bool {
        match &self.payload {
            EventPayload::Message(MessageFact::Mentioned(data)) => {
                data.mentioned.entity_type == "user" && data.mentioned.entity_id == owner.as_ref()
            }
            EventPayload::Email(EmailTopicEvent::MessageReceived(data)) => &data.owner == owner,
            EventPayload::Email(EmailTopicEvent::ThreadLabelsUpdated(data)) => &data.owner == owner,
            EventPayload::Call(CallTopicEvent::Started(data)) => &data.created_by == owner,
            EventPayload::Call(CallTopicEvent::RecordArchived(data)) => {
                data.participants.contains(owner)
            }
            _ => true,
        }
    }

    /// The owner and id of the inbox a received or labeled email is in.
    /// Whoever the owner delegated that inbox to gets it too, as their own mail.
    pub fn mail_inbox(&self) -> Option<(&MacroUserIdStr<'static>, Uuid)> {
        match &self.payload {
            EventPayload::Email(EmailTopicEvent::MessageReceived(data)) => {
                Some((&data.owner, data.link_id))
            }
            EventPayload::Email(EmailTopicEvent::ThreadLabelsUpdated(data)) => {
                Some((&data.owner, data.link_id))
            }
            _ => None,
        }
    }

    /// The person an agent or bot made this change for: who invoked it, or
    /// whom it acted on behalf of. None for a person's own change, an
    /// autonomous bot's, and changes that say neither.
    ///
    /// An agent working for someone never starts their routines: a routine's
    /// agent step works for the routine's owner, and its writes carry no
    /// routine stamp, so this is what keeps it from starting its own routine
    /// again. Labels a program put on (`automated`) with no routine stamp are
    /// an agent working in the inbox owner's mail.
    pub fn agent_acting_for(&self) -> Option<&str> {
        match &self.payload {
            EventPayload::Document(DocumentTopicEvent::Created(data)) => {
                data.on_behalf_of.as_ref().map(|user| user.as_ref())
            }
            EventPayload::Document(DocumentTopicEvent::Updated(data)) => {
                data.on_behalf_of.as_ref().map(|user| user.as_ref())
            }
            EventPayload::Document(DocumentTopicEvent::Deleted(data)) => {
                data.on_behalf_of.as_ref().map(|user| user.as_ref())
            }
            EventPayload::Channel(ChannelTopicEvent::Created(data)) => {
                data.on_behalf_of.as_ref().map(|user| user.as_ref())
            }
            EventPayload::Message(MessageFact::Posted(data)) => {
                bot_invoker(&data.sender, data.triggered_by.as_deref())
            }
            EventPayload::Message(MessageFact::Mentioned(data)) => {
                bot_invoker(&data.sender, data.triggered_by.as_deref())
            }
            EventPayload::Message(MessageFact::AttachmentCreated(data)) => {
                bot_invoker(&data.actor, data.triggered_by.as_deref())
            }
            EventPayload::Message(MessageFact::Patched(data)) => data
                .completed_reply
                .as_ref()
                .and_then(|reply| bot_invoker(&reply.sender, reply.triggered_by.as_deref())),
            EventPayload::Property(PropertyTopicEvent::EntityPropertyUpdated(data)) => {
                data.on_behalf_of.as_ref().map(|user| user.as_ref())
            }
            EventPayload::Property(PropertyTopicEvent::EntityPropertyDeleted(data)) => {
                data.on_behalf_of.as_ref().map(|user| user.as_ref())
            }
            EventPayload::Property(PropertyTopicEvent::EntityPropertiesCleared(data)) => {
                data.on_behalf_of.as_ref().map(|user| user.as_ref())
            }
            EventPayload::Email(EmailTopicEvent::ThreadLabelsUpdated(data))
                if data.automated && self.routine_id.is_none() =>
            {
                Some(data.owner.as_ref())
            }
            _ => None,
        }
    }

    /// Whether an agent, a bot or a routine made this change rather than a
    /// person. Only these count against a routine's automated run budget, so
    /// a cycle of routines and agents starting each other runs down while a
    /// person's changes always start their routines.
    pub fn automated(&self) -> bool {
        if self.routine_id.is_some() || self.cascade.is_some() || self.agent_acting_for().is_some()
        {
            return true;
        }
        let is_bot = |actor: &Actor<'static>| actor.as_bot().is_some();
        match &self.payload {
            EventPayload::Document(DocumentTopicEvent::Created(data)) => {
                data.actor.as_ref().is_some_and(is_bot)
            }
            EventPayload::Document(DocumentTopicEvent::Updated(data)) => {
                data.actor.as_ref().is_some_and(is_bot)
            }
            EventPayload::Document(DocumentTopicEvent::Deleted(data)) => {
                data.actor.as_ref().is_some_and(is_bot)
            }
            EventPayload::Channel(ChannelTopicEvent::Created(data)) => is_bot(&data.actor),
            EventPayload::Message(MessageFact::Posted(data)) => is_bot(&data.sender),
            EventPayload::Message(MessageFact::Mentioned(data)) => is_bot(&data.sender),
            EventPayload::Message(MessageFact::Patched(data)) => is_bot(&data.actor),
            EventPayload::Message(MessageFact::AttachmentCreated(data)) => is_bot(&data.actor),
            EventPayload::Property(PropertyTopicEvent::EntityPropertyUpdated(data)) => {
                data.actor.as_ref().is_some_and(is_bot)
            }
            EventPayload::Property(PropertyTopicEvent::EntityPropertyDeleted(data)) => {
                data.actor.as_ref().is_some_and(is_bot)
            }
            EventPayload::Property(PropertyTopicEvent::EntityPropertiesCleared(data)) => {
                data.actor.as_ref().is_some_and(is_bot)
            }
            EventPayload::Email(EmailTopicEvent::ThreadLabelsUpdated(data)) => data.automated,
            _ => false,
        }
    }

    /// What caused the event, for routine cascades: the stamp wins; else the
    /// routine of a producer older than the stamp; else an agent's, bot's or
    /// program's change ([`Self::automated`]); else a person's, the clock's
    /// or an outside source's.
    pub fn cause(&self) -> crate::cascade::EventCause {
        use crate::cascade::EventCause;
        if let Some(cascade) = self.cascade {
            return EventCause::Run(cascade);
        }
        if let Some(routine) = self.routine_id {
            return EventCause::LegacyRoutine(routine);
        }
        if self.automated() {
            return EventCause::Automated {
                correlation: self.agent_correlation_id,
            };
        }
        EventCause::Root
    }

    /// Fail closed on attribution, identity and schema. Wildcard arms are
    /// deliberate: future source variants remain non-triggering by default.
    pub fn normalize(&self) -> Result<EventReference, EventRejection> {
        // All currently supported source schemas are version 1. A producer
        // version change requires reviewing eligibility before accepting it.
        if self.schema_version != 1 {
            return Err(EventRejection::UnsupportedSchema);
        }
        // People's, agents' and routines' changes all start routines. The
        // loop guards are per routine, at admission: a routine's own run, or
        // an agent working for its owner, never starts it, and changes an
        // agent, bot or routine made start each routine only so often
        // (`EventAdmissionService`).
        let event_id = EventId::try_from(self.event_id)?;
        let mut change_source = None;
        let mut property_change = None;
        let mut inbox = None;
        let mut labels_gained = Vec::new();
        let (event_name, entity_id, message_id) = match &self.payload {
            EventPayload::Document(event) => {
                let (name, id) = match event {
                    DocumentTopicEvent::Created(data) => {
                        if let Some(actor) = &data.actor {
                            macro_author(actor)?;
                        } else if data.on_behalf_of.is_none() {
                            return Err(EventRejection::UnsafeAttribution);
                        }
                        let name = if data.sub_type == Some(DocumentSubType::Task) {
                            EventName::TaskCreated
                        } else {
                            EventName::DocumentCreated
                        };
                        (name, &data.document_id)
                    }
                    DocumentTopicEvent::Deleted(data) => {
                        document_actor(
                            data.actor.as_ref(),
                            data.actor_user_id.as_ref(),
                            data.on_behalf_of.as_ref(),
                        )?;
                        if data.sub_type == Some(DocumentSubType::Task) {
                            return Err(EventRejection::UnsupportedEvent);
                        }
                        (EventName::DocumentDeleted, &data.document_id)
                    }
                    DocumentTopicEvent::Updated(data) => {
                        if data.appearance_change.is_some() {
                            return Err(EventRejection::UnsupportedEvent);
                        }
                        document_actor(
                            data.actor.as_ref(),
                            data.actor_user_id.as_ref(),
                            data.on_behalf_of.as_ref(),
                        )?;
                        (EventName::DocumentUpdated, &data.document_id)
                    }
                    _ => return Err(EventRejection::UnsupportedEvent),
                };
                let id = Uuid::parse_str(id).map_err(|_| EventRejection::InvalidEntityId)?;
                (name, id, None)
            }
            EventPayload::Channel(event) => match event {
                ChannelTopicEvent::Created(data) => {
                    macro_author(&data.actor)?;
                    (EventName::ChannelCreated, data.channel_id, None)
                }
                _ => return Err(EventRejection::UnsupportedEvent),
            },
            EventPayload::Message(fact) => match fact {
                MessageFact::Posted(data) => {
                    let channel_id = channel_parent(&data.parent)?;
                    macro_author(&data.sender)?;
                    // An agent's silent post is a placeholder or a step on the
                    // way ("thinking…"); its finished reply arrives as an edit
                    // carrying `completed_reply`, and is the post.
                    if data.sender.as_bot().is_some() && data.silent {
                        return Err(EventRejection::UnsupportedEvent);
                    }
                    (
                        EventName::ChannelMessagePosted,
                        channel_id,
                        Some(data.message_id),
                    )
                }
                MessageFact::Mentioned(data) => {
                    let channel_id = channel_parent(&data.parent)?;
                    macro_author(&data.sender)?;
                    if data.mentioned.entity_type != "user" {
                        return Err(EventRejection::UnsupportedEvent);
                    }
                    (
                        EventName::ChannelMentioned,
                        channel_id,
                        Some(data.message_id),
                    )
                }
                MessageFact::Patched(data) => {
                    let channel_id = channel_parent(&data.parent)?;
                    macro_author(&data.actor)?;
                    if let Some(reply) = &data.completed_reply {
                        // An agent's finished reply: news like a new post.
                        (
                            EventName::ChannelMessagePosted,
                            channel_id,
                            Some(reply.message_id),
                        )
                    } else if data.actor.as_bot().is_some() {
                        // An agent rewriting its reply as it works.
                        return Err(EventRejection::UnsupportedEvent);
                    } else {
                        (
                            EventName::ChannelMessagePatched,
                            channel_id,
                            Some(data.message_id),
                        )
                    }
                }
                MessageFact::AttachmentCreated(data) => {
                    let channel_id = channel_parent(&data.parent)?;
                    macro_author(&data.actor)?;
                    (
                        EventName::ChannelMessageAttachmentCreated,
                        channel_id,
                        Some(data.message_id),
                    )
                }
                MessageFact::Other => return Err(EventRejection::UnsupportedEvent),
            },
            EventPayload::Property(event) => {
                let task_event = task_property_event(event)?;
                let id = Uuid::parse_str(task_event.entity_id)
                    .map_err(|_| EventRejection::InvalidEntityId)?;
                change_source = task_event.source;
                property_change = task_event.change;
                (task_event.name, id, None)
            }
            EventPayload::Email(EmailTopicEvent::MessageReceived(data)) => {
                // The email domain emits this only for newly received mail,
                // never sent messages, drafts or historical backfills.
                if data.is_spam_or_trash {
                    return Err(EventRejection::UnsupportedEvent);
                }
                inbox = Some(data.link_id);
                labels_gained = data.labels_gained.clone();
                (
                    EventName::EmailMessageReceived,
                    data.thread_id,
                    Some(data.message_id),
                )
            }
            EventPayload::Email(EmailTopicEvent::ThreadLabelsUpdated(data)) => {
                // Only labels the thread didn't have. Labels an agent or a
                // routine put on count too (see `automated`).
                if data.labels_gained.is_empty() {
                    return Err(EventRejection::UnsupportedEvent);
                }
                inbox = Some(data.link_id);
                labels_gained = data.labels_gained.clone();
                (EventName::EmailLabeled, data.thread_id, data.message_id)
            }
            EventPayload::Email(_) => return Err(EventRejection::UnsupportedEvent),
            EventPayload::Call(CallTopicEvent::Started(data)) => {
                // The creator is always a Macro account; the call is theirs.
                (EventName::CallStarted, data.call_id, None)
            }
            EventPayload::Call(CallTopicEvent::RecordArchived(data)) => {
                // A call ends when its people leave, not by anyone's action;
                // it is theirs only if a Macro account joined it.
                if data.participants.is_empty() {
                    return Err(EventRejection::UnsafeAttribution);
                }
                (EventName::CallEnded, data.call_id, None)
            }
            EventPayload::Call(_) => return Err(EventRejection::UnsupportedEvent),
            // The clock, not anyone's action: there is no actor to check, and
            // the task is for every owner who can see it, like its changes.
            EventPayload::TaskDate(arrived) => {
                let name = match arrived.kind {
                    TaskDateKind::Due => EventName::TaskDue,
                    TaskDateKind::Start => EventName::TaskStarting,
                };
                (name, arrived.task_id, None)
            }
            EventPayload::Github(GithubWebhookTopicEvent::Received(delivery)) => {
                // Every event GitHub sends may trigger; its name only has to be one
                // a selector could name. Bots are left to each filter.
                if !github_selector::valid_event_name(&delivery.event) {
                    return Err(EventRejection::UnsupportedEvent);
                }
                return Ok(EventReference {
                    event_id,
                    event_name: EventName::Github,
                    source: EventSource::Github(Box::new(delivery.clone())),
                });
            }
        };
        Ok(EventReference {
            event_id,
            event_name,
            source: EventSource::Entity {
                entity_id,
                message_id,
                change_source,
                property_change,
                inbox,
                labels_gained,
            },
        })
    }
}

/// The event a change to this property publishes; `None` when several properties
/// changed at once.
fn task_property_event_name(definition_id: Option<Uuid>) -> EventName {
    match definition_id {
        Some(SystemPropertyKey::STATUS_UUID) => EventName::TaskStatusChanged,
        Some(SystemPropertyKey::PRIORITY_UUID) => EventName::TaskPriorityChanged,
        _ => EventName::TaskPropertyChanged,
    }
}

struct TaskPropertyEvent<'event> {
    name: EventName,
    entity_id: &'event str,
    source: Option<PropertyChangeSource>,
    change: Option<PropertyChange>,
}

fn task_property_event(
    event: &PropertyTopicEvent,
) -> Result<TaskPropertyEvent<'_>, EventRejection> {
    let (entity_type, entity_id, change, actor, fallback, on_behalf_of, source) = match event {
        PropertyTopicEvent::EntityPropertyUpdated(data) => {
            if data.value == data.previous_value {
                return Err(EventRejection::UnsupportedEvent);
            }
            (
                &data.entity_type,
                data.entity_id.as_str(),
                Some(PropertyChange::updated(
                    data.property_definition_id,
                    data.value.as_ref(),
                    data.previous_value.as_ref(),
                )),
                data.actor.as_ref(),
                data.actor_user_id.as_ref(),
                data.on_behalf_of.as_ref(),
                data.source.clone(),
            )
        }
        PropertyTopicEvent::EntityPropertyDeleted(data) => (
            &data.entity_type,
            data.entity_id.as_str(),
            Some(PropertyChange::removed(data.property_definition_id)),
            data.actor.as_ref(),
            data.actor_user_id.as_ref(),
            data.on_behalf_of.as_ref(),
            None,
        ),
        PropertyTopicEvent::EntityPropertiesCleared(data) => (
            &data.entity_type,
            data.entity_id.as_str(),
            None,
            data.actor.as_ref(),
            data.actor_user_id.as_ref(),
            data.on_behalf_of.as_ref(),
            None,
        ),
        _ => return Err(EventRejection::UnsupportedEvent),
    };
    // The properties domain resolves document subtypes before publishing.
    if *entity_type != PropertyEntityType::Task {
        return Err(EventRejection::UnsupportedEvent);
    }
    let name = task_property_event_name(change.as_ref().map(PropertyChange::definition_id));
    // GitHub reports what happened to a pull request whether or not its account
    // has a Macro user, so its status changes need no Macro actor.
    let from_github = name == EventName::TaskStatusChanged && source.is_some();
    if !from_github {
        document_actor(actor, fallback, on_behalf_of)?;
    } else if let Some(actor) = actor {
        macro_author(actor)?;
    }
    Ok(TaskPropertyEvent {
        name,
        entity_id,
        source,
        change,
    })
}
