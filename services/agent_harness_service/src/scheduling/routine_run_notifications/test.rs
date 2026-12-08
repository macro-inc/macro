use std::sync::Mutex;

use macro_user_id::user_id::MacroUserIdStr;
use notification_core::models::request::NotificationResult;
use notification_core::service::SendNotificationError;
use rootcause::Report;
use serde::Serialize;
use serde_json::json;
use {notification_core::models::Notification, notification_core::models::SendNotificationRequest};
use {scheduled_action_core::ports::RunTarget, scheduled_action_core::ports::RunTrigger};

use super::*;

const OWNER: &str = "macro|owner@example.com";

#[derive(Default)]
struct CapturingIngress(Mutex<Vec<serde_json::Value>>);

impl NotificationIngress for CapturingIngress {
    async fn send_notification<
        'a,
        T: Notification + Clone + 'static,
        U: Serialize + Send + Sync + 'static,
    >(
        &'a self,
        req: SendNotificationRequest<'a, T, U>,
    ) -> Result<Option<NotificationResult<'a>>, Report<SendNotificationError>> {
        self.0
            .lock()
            .unwrap()
            .push(serde_json::to_value(&req).expect("request serializes"));
        Ok(None)
    }
}

/// Report a run that ended with `end`, and return what was sent once the
/// send settles.
async fn sent(end: RunEnd) -> Vec<serde_json::Value> {
    sent_for(end, None).await
}

/// The same, for a run of a routine `parent` created.
async fn sent_for(end: RunEnd, parent: Option<&str>) -> Vec<serde_json::Value> {
    sent_with(end, parent, Vec::new()).await
}

/// The same, for a run refused because `apps_to_connect` are needed.
async fn sent_with(
    end: RunEnd,
    parent: Option<&str>,
    apps_to_connect: Vec<String>,
) -> Vec<serde_json::Value> {
    let ingress = Arc::new(CapturingIngress::default());
    let tracker = TaskTracker::new();
    let notifications = RoutineRunNotifications::new(Arc::clone(&ingress), tracker.clone());

    notifications.run_finished(FinishedRoutineRun {
        owner: MacroUserIdStr::parse_from_str(OWNER).unwrap(),
        routine_id: uuid::Uuid::nil(),
        routine_name: "Morning brief".to_string(),
        parent_name: parent.map(str::to_owned),
        trigger: RunTrigger::Scheduled,
        target: RunTarget::Agent,
        end,
        duration: chrono::Duration::seconds(3),
        apps_to_connect,
    });
    tracker.close();
    tracker.wait().await;

    ingress.0.lock().unwrap().clone()
}

#[tokio::test]
async fn a_successful_run_notifies_its_owner_in_the_inbox_only() {
    let sent = sent(RunEnd::Succeeded).await;

    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request["req"]["recipient_ids"], json!([OWNER]));
    assert_eq!(request["req"]["sender_id"], json!(null));
    assert_eq!(
        request["req"]["notification"]["tag"],
        "routine_run_finished"
    );
    assert_eq!(
        request["req"]["notification"]["content"],
        json!({
            "routineId": uuid::Uuid::nil(),
            "routineName": "Morning brief",
            "outcome": "succeeded",
        })
    );
    assert_eq!(request["build_apns"], json!(null), "no phone push");
}

#[tokio::test]
async fn every_run_that_did_not_succeed_notifies_as_failed() {
    for end in [RunEnd::Failed, RunEnd::Interrupted, RunEnd::AiLimitReached] {
        let sent = sent(end).await;
        assert_eq!(sent.len(), 1, "{end:?}");
        assert_eq!(
            sent[0]["req"]["notification"]["content"]["outcome"], "failed",
            "{end:?}"
        );
    }
}

#[tokio::test]
async fn a_sub_routines_run_names_the_routine_that_created_it() {
    let sent = sent_for(RunEnd::Succeeded, Some("Weekly planning")).await;

    assert_eq!(
        sent[0]["req"]["notification"]["content"]["routineName"],
        "Morning brief · from Weekly planning"
    );
}

#[tokio::test]
async fn a_run_its_owner_stopped_sends_nothing() {
    assert!(sent(RunEnd::Stopped).await.is_empty());
}

#[tokio::test]
async fn a_run_refused_for_a_disconnected_app_names_the_apps_to_reconnect() {
    let sent = sent_with(RunEnd::Failed, None, vec!["Linear".to_string()]).await;

    assert_eq!(sent.len(), 1, "one notification per run, no extra one");
    assert_eq!(
        sent[0]["req"]["notification"]["content"],
        json!({
            "routineId": uuid::Uuid::nil(),
            "routineName": "Morning brief",
            "outcome": "failed",
            "appsToConnect": ["Linear"],
        })
    );
    assert_eq!(sent[0]["build_apns"], json!(null), "no phone push");
}

/// A refused trigger the repository says to tell its owner about becomes one
/// inbox notification naming the routine, the reason and the record.
#[tokio::test]
async fn a_refused_trigger_notifies_its_owner_in_the_inbox_only() {
    let ingress = Arc::new(CapturingIngress::default());
    let tracker = TaskTracker::new();
    let notifications = RoutineRunNotifications::new(Arc::clone(&ingress), tracker.clone());
    let record = uuid::Uuid::from_u128(7);
    notifications.trigger_refused(scheduled_action_core::cascade::RefusalNotice {
        routine_id: uuid::Uuid::nil(),
        routine_name: "Triage inbox".to_string(),
        owner: OWNER.to_string(),
        reason: scheduled_action_core::cascade::BlockReason::Cycle,
        record_id: record,
    });
    tracker.close();
    tracker.wait().await;

    let sent = ingress.0.lock().unwrap().clone();
    assert_eq!(sent.len(), 1);
    let request = &sent[0];
    assert_eq!(request["req"]["recipient_ids"], json!([OWNER]));
    assert_eq!(
        request["req"]["notification"]["tag"],
        "routine_runs_not_started"
    );
    assert_eq!(
        request["req"]["notification"]["content"],
        json!({
            "routineId": uuid::Uuid::nil(),
            "routineName": "Triage inbox",
            "reason": "cycle",
            "runId": record,
        })
    );
    assert_eq!(request["build_apns"], json!(null), "no phone push");
}
