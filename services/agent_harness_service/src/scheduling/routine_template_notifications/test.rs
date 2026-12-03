use std::sync::Mutex;

use macro_user_id::user_id::MacroUserIdStr;
use model_owner::Owner;
use notification::domain::models::request::NotificationResult;
use notification::domain::models::{Notification, SendNotificationRequest};
use notification::domain::service::SendNotificationError;
use rootcause::Report;
use serde::Serialize;
use serde_json::json;

use super::*;

const FIRST_OWNER: &str = "macro|first@example.com";
const SECOND_OWNER: &str = "macro|second@example.com";

/// Captures each request; fails the ones for `failing` routines.
#[derive(Default)]
struct CapturingIngress {
    sent: Mutex<Vec<serde_json::Value>>,
    failing: Vec<uuid::Uuid>,
}

impl NotificationIngress for CapturingIngress {
    async fn send_notification<
        'a,
        T: Notification + Clone + 'static,
        U: Serialize + Send + Sync + 'static,
    >(
        &'a self,
        req: SendNotificationRequest<'a, T, U>,
    ) -> Result<Option<NotificationResult<'a>>, Report<SendNotificationError>> {
        let value = serde_json::to_value(&req).expect("request serializes");
        let routine = value["req"]["notification"]["content"]["routineId"].clone();
        if self.failing.iter().any(|id| json!(id) == routine) {
            return Err(Report::new(SendNotificationError::Other));
        }
        self.sent.lock().unwrap().push(value);
        Ok(None)
    }
}

fn routine(id: u128, name: &str, owner: Owner) -> DerivedRoutine {
    DerivedRoutine {
        id: uuid::Uuid::from_u128(id),
        name: name.to_owned(),
        owner,
    }
}

fn user(id: &'static str) -> Owner {
    Owner::User(MacroUserIdStr::parse_from_str(id).unwrap())
}

async fn sent(ingress: CapturingIngress, routines: Vec<DerivedRoutine>) -> Vec<serde_json::Value> {
    let ingress = Arc::new(ingress);
    let tracker = TaskTracker::new();
    let notifications = RoutineTemplateNotifications::new(Arc::clone(&ingress), tracker.clone());

    notifications.template_updated(TemplateUpdated {
        template_id: uuid::Uuid::from_u128(7),
        template_name: "Weekly digest".to_owned(),
        version: 3,
        routines,
    });
    tracker.close();
    tracker.wait().await;

    ingress.sent.lock().unwrap().clone()
}

#[tokio::test]
async fn each_derived_routine_notifies_its_owner_in_the_inbox_only() {
    let sent = sent(
        CapturingIngress::default(),
        vec![
            routine(1, "My digest", user(FIRST_OWNER)),
            routine(2, "Team digest", user(SECOND_OWNER)),
        ],
    )
    .await;

    assert_eq!(sent.len(), 2);
    let first = &sent[0];
    assert_eq!(first["req"]["recipient_ids"], json!([FIRST_OWNER]));
    assert_eq!(first["req"]["sender_id"], json!(null));
    assert_eq!(
        first["req"]["notification"]["tag"],
        "routine_template_updated"
    );
    assert_eq!(
        first["req"]["notification"]["content"],
        json!({
            "routineId": uuid::Uuid::from_u128(1),
            "routineName": "My digest",
            "templateId": uuid::Uuid::from_u128(7),
            "templateName": "Weekly digest",
        })
    );
    assert_eq!(first["build_apns"], json!(null), "no phone push");
    assert_eq!(
        first["uuid_to_write"],
        json!(notification_id(
            uuid::Uuid::from_u128(1),
            uuid::Uuid::from_u128(7),
            3
        )),
        "the same version notifies a routine once"
    );
    assert_ne!(first["uuid_to_write"], sent[1]["uuid_to_write"]);
    assert_eq!(sent[1]["req"]["recipient_ids"], json!([SECOND_OWNER]));
    assert_eq!(
        sent[1]["req"]["notification"]["content"]["routineId"],
        json!(uuid::Uuid::from_u128(2))
    );
}

#[tokio::test]
async fn one_failed_send_does_not_stop_the_rest() {
    let sent = sent(
        CapturingIngress {
            failing: vec![uuid::Uuid::from_u128(1)],
            ..CapturingIngress::default()
        },
        vec![
            routine(1, "My digest", user(FIRST_OWNER)),
            routine(2, "Team digest", user(SECOND_OWNER)),
        ],
    )
    .await;

    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0]["req"]["recipient_ids"], json!([SECOND_OWNER]));
}
