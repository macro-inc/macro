use std::sync::Mutex;

use crate::domain::models::{
    AgentReady, ComputerDetails, CreatedAccount, NewAgentAccount, PersonaSeed, TeamAgentRecord,
};
use chrono::{TimeZone, Utc};
use harness_id::HarnessId;
use hosted_runtimes::domain::ids::ComputerId;
use hosted_runtimes::domain::lifecycle::Failure;
use notification::domain::models::request::NotificationResult;
use notification::domain::models::{Notification, SendNotificationRequest};
use notification::domain::service::SendNotificationError;
use rootcause::Report;
use serde::Serialize;
use serde_json::json;

use super::*;

fn ready() -> SetupNotice {
    SetupNotice {
        computer_id: ComputerId::new_from_uuid(Uuid::from_u128(1)),
        team_id: Uuid::from_u128(2),
        harness_id: Some(HarnessId::new_from_uuid(Uuid::from_u128(
            0x0000_0000_0000_7000_8000_0000_0000_0c0c,
        ))),
        computer_name: "Build box".to_owned(),
        buyer: MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap(),
        agent: None,
        outcome: SetupOutcome::Ready,
    }
}

fn failed_at(hour: u32) -> SetupNotice {
    SetupNotice {
        harness_id: None,
        outcome: SetupOutcome::Failed {
            failure: Failure::Create,
            failed_at: Utc.with_ymd_and_hms(2026, 11, 13, hour, 0, 0).unwrap(),
        },
        ..ready()
    }
}

fn id(notice: &SetupNotice) -> Uuid {
    notification_id(notice.computer_id, &notice.outcome)
}

#[test]
fn every_delivery_of_an_outcome_has_one_notification_id_and_each_attempt_its_own() {
    let renamed = SetupNotice {
        computer_name: "Renamed box".to_owned(),
        ..ready()
    };
    let other_computer = SetupNotice {
        computer_id: ComputerId::new_from_uuid(Uuid::from_u128(3)),
        ..ready()
    };

    assert_eq!(id(&ready()), id(&renamed));
    assert_ne!(id(&ready()), id(&other_computer));
    assert_eq!(id(&failed_at(12)), id(&failed_at(12)));
    assert_ne!(id(&failed_at(12)), id(&failed_at(13)));
    assert_ne!(id(&ready()), id(&failed_at(12)));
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

/// The agents the notices read; only `get` is reached.
struct Agents(Vec<TeamAgentRecord>);

#[derive(Debug, thiserror::Error)]
#[error("unused")]
struct Unused;

impl TeamAgentRepository for Agents {
    type Err = Unused;

    async fn create_account(&self, _: &NewAgentAccount) -> Result<CreatedAccount, Unused> {
        Err(Unused)
    }

    async fn delete_account(&self, _: &MacroUserIdStr<'_>) -> Result<(), Unused> {
        Err(Unused)
    }

    async fn remove_seat(&self, _: &MacroUserIdStr<'_>) -> Result<(), Unused> {
        Err(Unused)
    }

    async fn get(&self, user_id: &MacroUserIdStr<'_>) -> Result<Option<TeamAgentRecord>, Unused> {
        Ok(self
            .0
            .iter()
            .find(|agent| agent.user_id.as_ref() == user_id.as_ref())
            .cloned())
    }

    async fn list_for_team(&self, _: Uuid) -> Result<Vec<TeamAgentRecord>, Unused> {
        Err(Unused)
    }

    async fn mark_online(&self, _: &MacroUserIdStr<'_>) -> Result<(), Unused> {
        Err(Unused)
    }
}

fn ada(created_by: Option<&str>) -> TeamAgentRecord {
    TeamAgentRecord {
        user_id: MacroUserIdStr::try_from("macro|ada@agents.macro.invalid".to_owned()).unwrap(),
        team_id: Uuid::from_u128(2),
        created_by: created_by.map(|inviter| MacroUserIdStr::try_from(inviter.to_owned()).unwrap()),
        persona_seed: PersonaSeed {
            creator_id: None,
            name: "Ada".to_owned(),
            job_description: "Triage support email.".to_owned(),
            personality: "Warm.".to_owned(),
            voice: None,
        },
        created_at: chrono::DateTime::UNIX_EPOCH,
        first_online_at: None,
    }
}

fn agent_ready() -> SetupNotice {
    SetupNotice {
        agent: Some(MacroUserIdStr::try_from("macro|ada@agents.macro.invalid".to_owned()).unwrap()),
        ..ready()
    }
}

fn agent_failed() -> SetupNotice {
    SetupNotice {
        agent: agent_ready().agent,
        ..failed_at(12)
    }
}

async fn sent(notice: SetupNotice, agents: Vec<TeamAgentRecord>) -> Vec<serde_json::Value> {
    let ingress = Arc::new(CapturingIngress::default());
    let notices = IngressSetupNotices::new(Arc::clone(&ingress), Agents(agents));
    SetupNotices::send(&notices, notice).await.unwrap();
    ingress.0.lock().unwrap().clone()
}

fn ada_is_up() -> AgentReady {
    AgentReady {
        computer_id: ready().computer_id,
        team_id: ready().team_id,
        computer: ComputerDetails {
            name: "Build box".to_owned(),
            harness_id: ready().harness_id,
        },
        inviter: MacroUserIdStr::try_from("macro|inviter@example.com".to_owned()).unwrap(),
        agent: agent_ready().agent.unwrap(),
        agent_name: "Ada".to_owned(),
    }
}

#[tokio::test]
async fn an_agent_invited_before_online_reports_is_still_told_about_when_macrod_connects() {
    // Backfilled as online: its workspace never reports, so the operator's
    // ready notice is the only one it gets.
    let legacy = TeamAgentRecord {
        first_online_at: Some(chrono::DateTime::UNIX_EPOCH),
        ..ada(Some("macro|inviter@example.com"))
    };

    let sent = sent(agent_ready(), vec![legacy]).await;

    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["req"]["recipient_ids"],
        json!(["macro|inviter@example.com"])
    );
    assert_eq!(sent[0]["uuid_to_write"], json!(id(&agent_ready())));
}

#[tokio::test]
async fn an_agent_computer_is_not_ready_when_macrod_connects_but_when_its_agent_is_up() {
    // macrod connecting doesn't start the agent; nothing is sent for it.
    assert_eq!(
        sent(agent_ready(), vec![ada(Some("macro|inviter@example.com"))]).await,
        Vec::<serde_json::Value>::new()
    );

    let ingress = Arc::new(CapturingIngress::default());
    let notices = IngressSetupNotices::new(Arc::clone(&ingress), Agents(vec![]));
    AgentReadyNotices::send(&notices, ada_is_up())
        .await
        .unwrap();
    let sent = ingress.0.lock().unwrap().clone();

    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["req"]["recipient_ids"],
        json!(["macro|inviter@example.com"])
    );
    assert_eq!(
        sent[0]["req"]["notification"]["content"]["agent"],
        json!({ "userId": "macro|ada@agents.macro.invalid", "name": "Ada" })
    );
    assert_eq!(
        sent[0]["req"]["notification"]["content"]["outcome"],
        json!({ "kind": "ready" })
    );
    // The computer's one ready notice: an older operator's, sent when macrod
    // connected, is the same notification.
    assert_eq!(sent[0]["uuid_to_write"], json!(id(&agent_ready())));
}

#[tokio::test]
async fn a_plain_computers_notice_goes_to_its_buyer_without_an_agent() {
    let sent = sent(ready(), vec![]).await;

    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["req"]["recipient_ids"],
        json!(["macro|owner@example.com"])
    );
    assert_eq!(sent[0]["req"]["notification"]["content"].get("agent"), None);
}

#[tokio::test]
async fn an_agent_computers_failure_goes_to_the_agents_inviter_by_the_agents_name() {
    let sent = sent(agent_failed(), vec![ada(Some("macro|inviter@example.com"))]).await;

    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0]["req"]["recipient_ids"],
        json!(["macro|inviter@example.com"])
    );
    assert_eq!(
        sent[0]["req"]["notification"]["content"]["agent"],
        json!({ "userId": "macro|ada@agents.macro.invalid", "name": "Ada" })
    );
}

#[tokio::test]
async fn a_removed_agent_or_a_deleted_inviter_has_no_one_to_tell() {
    assert_eq!(
        sent(agent_failed(), vec![]).await,
        Vec::<serde_json::Value>::new()
    );
    assert_eq!(
        sent(agent_failed(), vec![ada(None)]).await,
        Vec::<serde_json::Value>::new()
    );
}

fn ada_update_failed(update: u128, failure: RuntimeUpdateFailure) -> RuntimeUpdateFailedNotice {
    RuntimeUpdateFailedNotice {
        update_id: Uuid::from_u128(update),
        computer_id: ready().computer_id,
        agent: agent_ready().agent.unwrap(),
        version: semver::Version::parse("1.4.2").unwrap(),
        failure,
    }
}

async fn sent_update_failures(
    notices: Vec<RuntimeUpdateFailedNotice>,
    agents: Vec<TeamAgentRecord>,
) -> Vec<serde_json::Value> {
    let ingress = Arc::new(CapturingIngress::default());
    let sender = IngressSetupNotices::new(Arc::clone(&ingress), Agents(agents));
    for notice in notices {
        RuntimeUpdateNotices::send(&sender, notice).await.unwrap();
    }
    ingress.0.lock().unwrap().clone()
}

#[tokio::test]
async fn a_failed_teammate_update_tells_the_agents_inviter_once_per_update() {
    let sent = sent_update_failures(
        vec![
            ada_update_failed(7, RuntimeUpdateFailure::RolledBack),
            ada_update_failed(7, RuntimeUpdateFailure::RolledBack),
            ada_update_failed(8, RuntimeUpdateFailure::Held),
        ],
        vec![ada(Some("macro|inviter@example.com"))],
    )
    .await;

    assert_eq!(sent.len(), 3);
    assert_eq!(
        sent[0]["req"]["recipient_ids"],
        json!(["macro|inviter@example.com"])
    );
    assert_eq!(
        sent[0]["req"]["notification"],
        json!({
            "tag": "teammate_runtime_update_failed",
            "content": {
                "computerId": "00000000-0000-0000-0000-000000000001",
                "agent": { "userId": "macro|ada@agents.macro.invalid", "name": "Ada" },
                "version": "1.4.2",
                "outcome": "rolled_back",
            },
        })
    );
    assert_eq!(
        sent[2]["req"]["notification"]["content"]["outcome"],
        json!("held")
    );
    // Delivered like a failed computer setup: live, and pushed.
    assert_eq!(sent[0]["send_conn_gateway"], json!(true));
    assert_ne!(sent[0]["build_apns"], json!(null));
    // One notification per update, however often it is delivered.
    assert_eq!(sent[0]["uuid_to_write"], sent[1]["uuid_to_write"]);
    assert_ne!(sent[0]["uuid_to_write"], sent[2]["uuid_to_write"]);
}

#[tokio::test]
async fn a_failed_update_of_a_removed_agent_or_one_with_no_inviter_tells_no_one() {
    let failed = || ada_update_failed(7, RuntimeUpdateFailure::RollbackFailed);
    assert_eq!(
        sent_update_failures(vec![failed()], vec![]).await,
        Vec::<serde_json::Value>::new()
    );
    assert_eq!(
        sent_update_failures(vec![failed()], vec![ada(None)]).await,
        Vec::<serde_json::Value>::new()
    );
}
