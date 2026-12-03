use std::sync::{Arc, Mutex};

use databases_types::EntityKind;
use notification_core::models::request::NotificationResult;
use rootcause::Report;
use serde::Serialize;
use serde_json::json;
use uuid::Uuid;
use {notification_core::models::Notification, notification_core::models::SendNotificationRequest};
use {
    notification_core::service::NotificationIngress,
    notification_core::service::SendNotificationError,
};

use feature_flags_core::fake::FakeFeatureFlags;
use {feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue};
use macro_user_id::user_id::MacroUserIdStr;
use {feature_flags_core::FlagSnapshot, feature_flags_core::FlagValue};

use super::{FlaggedMerge, SharingNotices, names_any, retargeted};
use crm_core::record_merge::MERGE_FLAG;
use crm_core::record_merge::service::{MergeGate, MergeNotices, SharingOwner};
use crm_core::record_merge::{MergeError, MergeRecordType};

#[test]
fn a_cell_names_the_survivor_once_and_keeps_other_references() {
    let [survivor, first, second, contact] = [1u128, 2, 3, 4].map(Uuid::from_u128);
    let values = json!({"type": "EntityReference", "value": [
        {"entity_type": "COMPANY", "entity_id": first.to_string()},
        {"entity_type": "CONTACT", "entity_id": first.to_string()},
        {"entity_type": "COMPANY", "entity_id": survivor.to_string()},
        {"entity_type": "COMPANY", "entity_id": second.to_string()},
    ]});
    assert!(names_any(&values, EntityKind::Company, &[second]));
    assert!(!names_any(&values, EntityKind::Company, &[contact]));

    let refs = retargeted(&values, EntityKind::Company, &[first, second], survivor);
    let named: Vec<(EntityKind, String)> = refs
        .into_iter()
        .map(|reference| (reference.entity_type, reference.entity_id))
        .collect();
    assert_eq!(
        named,
        vec![
            (EntityKind::Company, survivor.to_string()),
            (EntityKind::Contact, first.to_string()),
        ]
    );
}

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

#[tokio::test]
async fn a_sharing_notice_is_filed_under_the_team_for_its_member_alone() {
    let ingress = Arc::new(CapturingIngress::default());
    let [team, merge] = [0x7Eu128, 0x3E].map(Uuid::from_u128);
    SharingNotices(ingress.clone())
        .sharing_rules_changed(
            team,
            merge,
            &[SharingOwner {
                user_id: "macro|member@example.com".to_string(),
                record_type: MergeRecordType::Company,
            }],
        )
        .await;

    let sent = ingress.0.lock().unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["req"]["notification_entity"],
        json!({ "entity_type": "team", "entity_id": team.to_string() }),
        "the inbox lists team notices; a user-filed one never shows"
    );
    assert_eq!(
        sent[0]["req"]["recipient_ids"],
        json!(["macro|member@example.com"])
    );
    assert_eq!(
        sent[0]["req"]["notification"]["content"],
        json!({ "teamId": team.to_string(), "reason": "companies_merged" })
    );
}

#[tokio::test]
async fn the_merge_gate_tells_an_unread_flag_from_an_off_one() {
    let user = |name: &str| MacroUserIdStr::try_from(format!("macro|{name}@example.com")).unwrap();
    let mut flags = FakeFeatureFlags::default();
    flags.set(
        user("on"),
        Ok(FlagSnapshot::new([(
            MERGE_FLAG.to_string(),
            FlagValue::Boolean(true),
        )])),
    );
    flags.set(
        user("off"),
        Ok(FlagSnapshot::new([(
            MERGE_FLAG.to_string(),
            FlagValue::Boolean(false),
        )])),
    );
    flags.set(user("timed-out"), Err("transport timed out".to_string()));
    let gate = FlaggedMerge(flags);

    assert!(gate.enabled_for(user("on")).await.unwrap());
    assert!(!gate.enabled_for(user("off")).await.unwrap());
    assert!(matches!(
        gate.enabled_for(user("timed-out")).await,
        Err(MergeError::AvailabilityUnknown)
    ));
}

#[tokio::test]
async fn a_merge_of_people_says_people_were_merged() {
    let ingress = Arc::new(CapturingIngress::default());
    let [team, merge] = [0x7Eu128, 0x3F].map(Uuid::from_u128);
    SharingNotices(ingress.clone())
        .sharing_rules_changed(
            team,
            merge,
            &[SharingOwner {
                user_id: "macro|member@example.com".to_string(),
                record_type: MergeRecordType::Contact,
            }],
        )
        .await;

    let sent = ingress.0.lock().unwrap();
    assert_eq!(
        sent[0]["req"]["notification"]["content"],
        json!({ "teamId": team.to_string(), "reason": "contacts_merged" })
    );
}
