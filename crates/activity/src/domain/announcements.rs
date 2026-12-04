//! Recipient policy and bounded best-effort activity delivery.

#[cfg(test)]
mod test;

use futures::{StreamExt as _, stream};
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    time::Duration,
};

use super::{
    events::{ActivityTopicEvent, ActivityWireRow, PurgeRecipient},
    models::{Action, Activity, PurgedActivity},
    ports::{ActivityAudienceExpander, ActivityEventPublisher, ActivityRealtimePublisher},
    visible_reads::requires_current_visibility,
};

/// Realtime must not hold up materialization while a broker or audience lookup
/// is unavailable. Clients refetch on reconnect to recover missed delivery.
const ANNOUNCEMENT_BUDGET: Duration = Duration::from_secs(5);
const MAX_CONCURRENT_DELIVERIES: usize = 16;

/// The users a purge reaches: each row's subject, told the ids of the
/// purged entities it named, and each subject's teammates, told no ids.
///
/// An id goes only to a subject of that entity's rows, and only for entity
/// kinds whose rows never reach anyone who can't see them: a subject can
/// move a task into a project they never saw, and that project's id must
/// stay private. Principals nothing can subscribe as (bots) are left out.
fn purge_recipients(purged: &PurgedActivity) -> Vec<PurgeRecipient> {
    let mut recipients = BTreeMap::<&str, BTreeSet<&str>>::new();
    for teammate in &purged.teammates {
        recipients.entry(teammate).or_default();
    }
    for (subject, entities) in &purged.subjects {
        let known = entities
            .iter()
            .filter(|(kind, _)| !requires_current_visibility(*kind))
            .map(|(_, id)| id.as_str());
        recipients.entry(subject).or_default().extend(known);
    }
    recipients
        .into_iter()
        .filter(|(user, _)| MacroUserIdStr::parse_from_str(user).is_ok())
        .map(|(user, entity_ids)| PurgeRecipient {
            user_id: user.to_owned(),
            entity_ids: entity_ids.into_iter().map(str::to_owned).collect(),
        })
        .collect()
}

/// Most user and entity ids one `activity.purged` event names. Each is under
/// 100 bytes, so an event stays far below the broker's 1 MB message limit.
const MAX_PURGE_EVENT_IDS: usize = 2_000;

/// `recipients` split into `activity.purged` events of at most
/// [`MAX_PURGE_EVENT_IDS`] ids each. A recipient with more entity ids than
/// that is named in several events, each with some of them.
fn purge_events(recipients: Vec<PurgeRecipient>) -> Vec<ActivityTopicEvent> {
    let mut events = Vec::new();
    let mut batch = Vec::new();
    let mut ids_in_batch = 0;
    for PurgeRecipient {
        user_id,
        entity_ids,
    } in recipients
    {
        let mut entity_ids = entity_ids.into_iter().peekable();
        loop {
            if ids_in_batch == MAX_PURGE_EVENT_IDS {
                events.push(ActivityTopicEvent::Purged {
                    recipients: std::mem::take(&mut batch),
                });
                ids_in_batch = 0;
            }
            let room = MAX_PURGE_EVENT_IDS - ids_in_batch - 1;
            let chunk: Vec<_> = entity_ids.by_ref().take(room).collect();
            ids_in_batch += 1 + chunk.len();
            batch.push(PurgeRecipient {
                user_id: user_id.clone(),
                entity_ids: chunk,
            });
            if entity_ids.peek().is_none() {
                break;
            }
        }
    }
    if !batch.is_empty() {
        events.push(ActivityTopicEvent::Purged { recipients: batch });
    }
    events
}

/// Expands entity audiences, deduplicates recipients, and announces committed rows.
pub struct ActivityAnnouncements<P, A> {
    publisher: P,
    audience: A,
}

impl<P: ActivityEventPublisher, A: ActivityAudienceExpander> ActivityAnnouncements<P, A> {
    /// Creates an announcer over transport and current-access ports.
    pub fn new(publisher: P, audience: A) -> Self {
        Self {
            publisher,
            audience,
        }
    }

    async fn recipients(&self, rows: &[(EntityType, &str, &str)]) -> Vec<BTreeSet<String>> {
        let mut audiences = HashMap::new();
        let mut recipients = Vec::with_capacity(rows.len());
        for &(kind, id, subject) in rows {
            if let std::collections::hash_map::Entry::Vacant(entry) = audiences.entry((kind, id)) {
                // A form's grantees are mostly its respondents (View: a channel
                // it was posted in, a public form's signed-in visitors), and its
                // activity names who responded and when, which only its editors
                // may read through the timeline. Its rows reach their subject
                // alone; editors read the rest through that Edit-gated timeline.
                let users = if kind == EntityType::Form {
                    Vec::new()
                } else {
                    match self.audience.entity_audience(kind, id).await {
                        Ok(users) => users,
                        Err(error) => {
                            tracing::warn!(?error, entity_type = ?kind, entity_id = id, "activity audience lookup failed");
                            Vec::new()
                        }
                    }
                };
                entry.insert(users);
            }
            let mut row_recipients: BTreeSet<String> = audiences[&(kind, id)]
                .iter()
                .map(|user| user.as_ref().to_owned())
                .collect();
            // Project moves can originate in a project the subject has never seen.
            // Its identifier must remain private, including after access is revoked.
            // Other domains retain their existing subject-feed behavior.
            if let Ok(viewer) = MacroUserIdStr::parse_from_str(subject) {
                let allowed = !matches!(
                    kind,
                    EntityType::Initiative
                        | EntityType::CrmCompany
                        | EntityType::CrmContact
                        | EntityType::CrmPipeline
                ) || row_recipients.contains(subject)
                    || self
                        .audience
                        .viewer_can_see(kind, id, &viewer)
                        .await
                        .unwrap_or(false);
                if allowed {
                    row_recipients.insert(subject.to_owned());
                }
            }
            recipients.push(row_recipients);
        }
        recipients
    }

    async fn deliver(&self, events: Vec<ActivityTopicEvent>) {
        stream::iter(events)
            .for_each_concurrent(MAX_CONCURRENT_DELIVERIES, |event| async move {
                if let Err(error) = self.publisher.publish(event).await {
                    tracing::warn!(?error, "activity announcement failed");
                }
            })
            .await;
    }

    async fn bounded(&self, delivery: impl Future<Output = ()>) {
        if tokio::time::timeout(ANNOUNCEMENT_BUDGET, delivery)
            .await
            .is_err()
        {
            tracing::warn!("activity announcement exceeded delivery budget");
        }
    }
}

impl<P: ActivityEventPublisher, A: ActivityAudienceExpander> ActivityRealtimePublisher
    for ActivityAnnouncements<P, A>
{
    async fn publish_recorded(&self, activities: &[Activity]) {
        self.bounded(async {
            let keys: Vec<_> = activities
                .iter()
                .map(|a| (a.entity_type, a.entity_id.as_str(), a.subject_id.as_str()))
                .collect();
            let recipients = self.recipients(&keys).await;
            let mut task_audiences = HashMap::<String, BTreeSet<String>>::new();
            let mut deliveries: HashMap<String, Vec<ActivityWireRow>> = HashMap::new();
            for (activity, users) in activities.iter().zip(recipients) {
                let task_id = match &activity.action {
                    Action::TaskAdded(change) | Action::TaskRemoved(change) => {
                        Some(&change.task_id)
                    }
                    _ => None,
                };
                if let Some(task_id) = task_id
                    && !task_audiences.contains_key(task_id)
                {
                    let audience = self
                        .audience
                        .entity_audience(EntityType::Document, task_id)
                        .await;
                    let allowed = match audience {
                        Ok(users) => users.into_iter().map(|user| user.to_string()).collect(),
                        Err(error) => {
                            tracing::warn!(?error, "task activity audience lookup failed");
                            BTreeSet::new()
                        }
                    };
                    task_audiences.insert(task_id.clone(), allowed);
                }
                let row = ActivityWireRow::from_activity(activity);
                for user in users {
                    // A project grant alone never reveals an associated task. Public-link
                    // viewers recover through authorized history reads on refetch.
                    if let Some(task_id) = task_id
                        && !task_audiences[task_id].contains(&user)
                    {
                        continue;
                    }
                    deliveries.entry(user).or_default().push(row.clone());
                }
            }
            let mut events: Vec<_> = deliveries
                .into_iter()
                .map(|(recipient_id, activities)| ActivityTopicEvent::Recorded {
                    recipient_id,
                    activities,
                })
                .collect();
            let session_rows: Vec<_> = activities
                .iter()
                // Reads (`opened`) never reach session viewers, as in the read path.
                .filter(|activity| {
                    activity.agent_correlation_id.is_some()
                        && !matches!(activity.action, Action::Opened)
                })
                .map(ActivityWireRow::from_activity)
                .collect();
            if !session_rows.is_empty() {
                events.push(ActivityTopicEvent::SessionRecorded {
                    activities: session_rows,
                });
            }
            self.deliver(events).await;
        })
        .await;
    }

    #[tracing::instrument(
        name = "activity.announce_purge",
        skip_all,
        fields(event_count = tracing::field::Empty)
    )]
    async fn publish_purged(&self, purged: &PurgedActivity) {
        let events = purge_events(purge_recipients(purged));
        tracing::Span::current().record("event_count", events.len());
        if events.is_empty() {
            return;
        }
        self.bounded(self.deliver(events)).await;
    }
}
