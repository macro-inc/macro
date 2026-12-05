//! Tells the owner of each routine activated from a template that the
//! template has a new version: one `routine_template_updated` notification per
//! routine, for its owner to accept or ignore from the routine. Like run
//! notifications, these land in the inbox only, with no phone push.

#[cfg(test)]
mod test;

use std::collections::HashSet;
use std::sync::Arc;

use model_entity::EntityType;
use model_notifications::RoutineTemplateUpdatedMetadata;
use notification::domain::models::SendNotificationRequestBuilder;
use notification::domain::service::NotificationIngress;
use scheduled_action::domain::ports::{TemplateUpdateObserver, TemplateUpdated};
use scheduled_action::domain::templates::DerivedRoutine;
use tokio_util::task::TaskTracker;
use tracing::Instrument;

/// Namespace of the ids derived for template update notifications.
const NOTIFICATION_ID_NAMESPACE: uuid::Uuid =
    uuid::Uuid::from_u128(0x726f_7574_696e_652d_7465_6d70_6c61_7465);

/// One notification per routine and template version: ingress creates
/// idempotently on the id, so a version published twice notifies once.
fn notification_id(routine: uuid::Uuid, template: uuid::Uuid, version: i64) -> uuid::Uuid {
    uuid::Uuid::new_v5(
        &NOTIFICATION_ID_NAMESPACE,
        format!("routine_template_updated:{routine}:{template}:{version}").as_bytes(),
    )
}

/// Sends template update notifications through the notification ingress.
pub struct RoutineTemplateNotifications<Ingress> {
    ingress: Arc<Ingress>,
    tracker: TaskTracker,
}

impl<Ingress> Clone for RoutineTemplateNotifications<Ingress> {
    fn clone(&self) -> Self {
        Self {
            ingress: Arc::clone(&self.ingress),
            tracker: self.tracker.clone(),
        }
    }
}

impl<Ingress: NotificationIngress> RoutineTemplateNotifications<Ingress> {
    /// Sends on `tracker`, so shutdown waits for them.
    pub fn new(ingress: Arc<Ingress>, tracker: TaskTracker) -> Self {
        Self { ingress, tracker }
    }

    #[tracing::instrument(
        name = "routine.template.notify_update",
        skip_all,
        fields(
            template_id = %update.template_id,
            version = update.version,
            routines = update.routines.len(),
            failed = tracing::field::Empty,
        )
    )]
    async fn notify(&self, update: TemplateUpdated) {
        let mut failed = 0_usize;
        for routine in &update.routines {
            if !self.notify_routine(&update, routine).await {
                failed += 1;
            }
        }
        tracing::Span::current().record("failed", failed);
    }

    /// Whether the routine's owner was sent the update; a team- or
    /// bot-owned routine has no one to tell.
    async fn notify_routine(&self, update: &TemplateUpdated, routine: &DerivedRoutine) -> bool {
        let Some(owner) = routine.owner.as_user() else {
            return true;
        };
        let request = SendNotificationRequestBuilder {
            notification_entity: EntityType::ScheduledAction
                .with_entity_string(routine.id.to_string()),
            secondary_notification_entity: None,
            notification: RoutineTemplateUpdatedMetadata {
                routine_id: routine.id,
                routine_name: routine.name.clone(),
                template_id: update.template_id,
                template_name: update.template_name.clone(),
            },
            sender_id: None,
            recipient_ids: HashSet::from([owner.clone()]),
        }
        .into_request_with_id(notification_id(
            routine.id,
            update.template_id,
            update.version,
        ))
        .with_conn_gateway();
        self.ingress
            .send_notification(request)
            .await
            .inspect_err(|error| {
                tracing::warn!(
                    ?error,
                    routine_id = %routine.id,
                    "failed to enqueue a routine template update notification"
                );
            })
            .is_ok()
    }
}

impl<Ingress: NotificationIngress> TemplateUpdateObserver
    for RoutineTemplateNotifications<Ingress>
{
    fn template_updated(&self, update: TemplateUpdated) {
        let notifications = self.clone();
        // Parent on the publish span so the sends stay in its trace.
        self.tracker
            .spawn(async move { notifications.notify(update).await }.in_current_span());
    }
}
