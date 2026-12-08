use std::sync::Mutex;

use agent_mail_events::{MailChangedMetadata, MailReceivedMetadata};
use macro_user_id::cowlike::CowLike;
use tokio::sync::Notify;

use super::*;

const ADA: &str = "macro|ada@agents.macro.invalid";
const BEN: &str = "macro|ben@agents.macro.invalid";

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

/// Hands out queued hints, then waits forever.
#[derive(Default)]
struct QueuedHints {
    hints: Mutex<Vec<MailHint>>,
    drained: Notify,
}

impl MailHintConsumer for QueuedHints {
    async fn recv(&self) -> Result<MailHint, Report> {
        let next = self.hints.lock().expect("fixture lock").pop();
        match next {
            Some(hint) => Ok(hint),
            None => {
                self.drained.notify_one();
                std::future::pending().await
            }
        }
    }
}

#[tokio::test]
async fn a_subscriber_hears_only_its_own_agents_mail() {
    let ada_changed = MailHint::from_event(
        &AgentMailTopicEvent::Changed(MailChangedMetadata {
            recipient_user_id: user(ADA),
            message_ids: vec!["queued-k1".to_owned(), "sent-k1".to_owned()],
        }),
        None,
    );
    let ben_received = MailHint::from_event(
        &AgentMailTopicEvent::Received(MailReceivedMetadata {
            recipient_user_id: user(BEN),
            message_id: "msg-1".to_owned(),
            received_at: "2026-12-01T10:00:00Z".parse().unwrap(),
            injection_risk: agent_mail_events::InjectionRisk::None,
            expected_from_domain: None,
            traceparent: None,
        }),
        None,
    );
    let consumer = QueuedHints::default();
    // Popped from the end: Ben's hint first, then Ada's.
    *consumer.hints.lock().unwrap() = vec![ada_changed.clone(), ben_received.clone()];
    let realtime = AgentMailRealtime::default();
    let mut ada = realtime.subscribe(user(ADA));
    let mut ben = realtime.subscribe(user(BEN));

    tokio::select! {
        result = realtime.run(&consumer) => panic!("run ended: {result:?}"),
        () = consumer.drained.notified() => {}
    }

    assert_eq!(ada.recv().await, Some(ada_changed));
    assert!(ada.try_recv().is_err());
    assert_eq!(
        ben.recv().await.map(|hint| hint.message_ids),
        Some(vec!["msg-1".to_owned()]),
        "a received message is a hint too"
    );
}
