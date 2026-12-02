use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use super::*;
use crate::domain::{
    models::{Delivery, SharedAccess, SoupRealtimeMessage},
    ports::SoupRealtimePublisher,
    service::SoupRealtimeServiceImpl,
};

struct SessionAccess {
    entity: Entity<'static>,
    viewers: Mutex<Vec<MacroUserIdStr<'static>>>,
}

impl UserAccessExpander for Arc<SessionAccess> {
    async fn expand_user_access(
        &self,
        entities: &[Entity<'static>],
    ) -> Result<Vec<SharedAccess>, Report> {
        if entities.is_empty() {
            return Ok(Vec::new());
        }
        assert_eq!(entities, std::slice::from_ref(&self.entity));
        Ok(vec![SharedAccess {
            entities: entities.to_vec(),
            users: self.viewers.lock().unwrap().clone(),
        }])
    }

    async fn current_channel_members(
        &self,
        _: &str,
    ) -> Result<Vec<MacroUserIdStr<'static>>, Report> {
        unreachable!("channel memberships are not addressed by session patches");
    }
}

#[derive(Clone, Default)]
struct Publisher(Arc<Mutex<Vec<SoupRealtimeMessage>>>);

impl SoupRealtimePublisher for Publisher {
    async fn publish(&self, message: SoupRealtimeMessage) -> Result<(), Report> {
        self.0.lock().unwrap().push(message);
        Ok(())
    }
}

#[tokio::test]
async fn session_updates_and_deletion_reach_each_grant_holder_once() {
    let session = AgentSessionId::new();
    let entity = EntityType::AgentSession.with_entity_string(session.to_string());
    let owner = MacroUserIdStr::try_from_email("owner@example.com").unwrap();
    let viewer = MacroUserIdStr::try_from_email("viewer@example.com").unwrap();
    let tracking = MacroUserIdStr::try_from_email("tracking@example.com").unwrap();
    let access = Arc::new(SessionAccess {
        entity: entity.clone(),
        viewers: Mutex::new(vec![owner.clone(), viewer.clone(), viewer.clone()]),
    });
    let publisher = Publisher::default();
    let signal = SoupWorkRegistrationSignal::new(
        Arc::new(SoupRealtimeServiceImpl::new(
            access.clone(),
            publisher.clone(),
        )),
        Arc::new(access.clone()),
    );

    signal
        .session_changed_for(session, vec![tracking.clone(), viewer.clone()])
        .await
        .unwrap();
    let mut viewers = signal.viewers_before_delete(session).await.unwrap();
    viewers.push(tracking.clone());
    access.viewers.lock().unwrap().clear();
    signal.session_deleted(session, viewers).await.unwrap();

    let mut messages = publisher.0.lock().unwrap();
    let delivered: Vec<_> = messages.drain(..).collect();
    assert_eq!(
        delivered,
        [
            SoupRealtimeMessage::new(owner.clone(), Patch::Updated(entity.clone())),
            SoupRealtimeMessage::new(tracking.clone(), Patch::Updated(entity.clone())),
            SoupRealtimeMessage::new(viewer.clone(), Patch::Updated(entity.clone())),
            SoupRealtimeMessage::new(owner.clone(), Patch::Deleted(entity.clone())),
            SoupRealtimeMessage::new(tracking, Patch::Deleted(entity.clone())),
            SoupRealtimeMessage::new(viewer, Patch::Deleted(entity.clone())),
        ]
    );
}

#[derive(Default)]
struct FlakyDelivery(AtomicUsize);

impl SoupRealtimeService for FlakyDelivery {
    async fn notify_users(&self, _: Vec<SoupRealtimePatch>) -> Result<Delivery, Report> {
        if self.0.fetch_add(1, Ordering::Relaxed) == 0 {
            return Err(rootcause::report!("transient failure"));
        }
        Ok(Delivery::default())
    }
}

#[tokio::test(start_paused = true)]
async fn session_signal_retries_transient_publish_failure() {
    let session = AgentSessionId::new();
    let delivery = Arc::new(FlakyDelivery::default());
    let signal = SoupWorkRegistrationSignal::new(
        delivery.clone(),
        Arc::new(Arc::new(SessionAccess {
            entity: EntityType::AgentSession.with_entity_string(session.to_string()),
            viewers: Mutex::new(Vec::new()),
        })),
    );

    signal.session_changed_for(session, vec![]).await.unwrap();
    assert_eq!(delivery.0.load(Ordering::Relaxed), 2);
}
