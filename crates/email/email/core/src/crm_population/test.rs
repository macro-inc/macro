mod fakes;

use super::*;
use ::crm_core::{
    email_policy_work::{
        EmailPolicyHistoryContact, EmailPolicyHistoryCursor, EmailPolicyHistoryPage,
    },
    email_privacy::EmailContributionMailbox,
    model::CrmError,
};
use email_types::service::backfill::PopulateCrmContactPayload;
use email_types::service::crm_population::{CrmPopulationContact, CrmPopulationMessage};
use fakes::*;
use std::time::Duration;
use uuid::Uuid;

fn delivered(email: &str) -> CrmPopulationMessage {
    CrmPopulationMessage::Contact(CrmPopulationContact {
        uncoalesced: false,
        link_id: LINK,
        claim: CLAIM,
        contact: contact(email),
    })
}

fn hints(last_at: i64, is_sent: bool) -> ContactHints {
    ContactHints {
        first_at: at(50),
        last_at: at(last_at),
        is_sent,
        name: Some("Buyer".into()),
    }
}

fn retried_within(disposition: PopulationDisposition, low: Duration, high: Duration) {
    let PopulationDisposition::Retry { after } = disposition else {
        panic!("retried: {disposition:?}")
    };
    assert!(
        (low..=high).contains(&after),
        "{after:?} not in {low:?}..={high:?}"
    );
}

#[tokio::test]
async fn requests_send_only_for_correspondents_without_a_queued_message() {
    let fake = Fake::default();
    fake.0.lock().unwrap().record = Some(vec![Some(CLAIM), None]);
    let requests = fake.service().requests;

    requests
        .request(
            LINK,
            vec![contact("queued@example.com"), contact("new@example.com")],
        )
        .await
        .unwrap();

    assert_eq!(fake.calls(), ["record", "send", "confirm"]);
    let state = fake.0.lock().unwrap();
    let claim = CLAIM;
    let [(deduplication, CrmPopulationMessage::Contact(sent))] = state.sent.as_slice() else {
        panic!("one message: {:?}", state.sent)
    };
    assert_eq!(
        (*deduplication, sent.claim, sent.link_id),
        (claim, claim, LINK)
    );
    assert_eq!(sent.contact.contact_email, "new@example.com");
}

#[tokio::test]
async fn failed_sends_leave_publication_unconfirmed() {
    let fake = Fake::default();
    fake.0.lock().unwrap().record = Some(vec![Some(CLAIM)]);
    fake.fail("send");

    let result = fake
        .service()
        .requests
        .request(LINK, vec![contact("new@example.com")])
        .await;

    assert!(result.is_err());
    assert_eq!(fake.calls(), ["record", "send"]);
    let state = fake.0.lock().unwrap();
    assert!(state.confirmed.is_empty());
}

#[tokio::test]
async fn requests_are_each_sent_with_the_claim_they_asked_for_when_the_record_answer_is_lost() {
    let fake = Fake::default();
    fake.fail("record");

    fake.service()
        .requests
        .request(
            LINK,
            vec![contact("a@example.com"), contact("b@example.com")],
        )
        .await
        .unwrap();

    // A record that went through gave these claims their entries.
    let state = fake.0.lock().unwrap();
    let sent: Vec<Uuid> = state.sent.iter().map(|(claim, _)| *claim).collect();
    assert_eq!(sent, state.recorded_claims);
    assert_eq!(sent.len(), 2);
}

#[tokio::test]
async fn a_population_runs_on_its_merged_hints_inside_a_team_slot() {
    let fake = Fake::default();
    fake.0.lock().unwrap().taken = PendingContact::Claimed(hints(900, true));

    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;

    assert_eq!(disposition, PopulationDisposition::Done);
    assert_eq!(
        fake.calls(),
        [
            "link",
            "team",
            "team_slot",
            "hold",
            "take",
            "populate",
            "settle",
            "release"
        ]
    );
    let state = fake.0.lock().unwrap();
    let [populated] = state.populated.as_slice() else {
        panic!("one population")
    };
    assert_eq!(
        (populated.first_at, populated.last_at, populated.is_sent),
        (at(50), at(900), true)
    );
    assert_eq!(populated.contact_name.as_deref(), Some("Buyer"));
    assert_eq!(populated.contact_email, "buyer@example.com");
}

#[tokio::test]
async fn an_adopted_entry_does_not_erase_the_delivered_requests_hints() {
    let fake = Fake::default();
    fake.0.lock().unwrap().taken = PendingContact::Claimed(ContactHints {
        first_at: at(100),
        last_at: at(200),
        is_sent: false,
        name: None,
    });
    let message = CrmPopulationMessage::Contact(CrmPopulationContact {
        uncoalesced: false,
        link_id: LINK,
        claim: CLAIM,
        contact: PopulateCrmContactPayload {
            first_at: at(50),
            last_at: at(300),
            is_sent: true,
            contact_name: Some("Buyer".into()),
            ..contact("buyer@example.com")
        },
    });
    assert_eq!(
        fake.service().process(&message, 1).await,
        PopulationDisposition::Done
    );
    let state = fake.0.lock().unwrap();
    let [populated] = state.populated.as_slice() else {
        panic!("one population")
    };
    assert_eq!(
        (populated.first_at, populated.last_at, populated.is_sent),
        (at(50), at(300), true)
    );
    assert_eq!(populated.contact_name.as_deref(), Some("Buyer"));
}

#[tokio::test]
async fn a_busy_team_hides_the_message_without_touching_the_database_any_further() {
    let fake = Fake::default();
    fake.0.lock().unwrap().slot = false;

    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;

    retried_within(
        disposition,
        Duration::from_millis(2500),
        Duration::from_secs(5),
    );
    assert_eq!(fake.calls(), ["link", "team", "team_slot"]);

    let fake = Fake::default();
    fake.fail("team_slot");
    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 20)
        .await;
    // A team paused for long backs each mailbox off for up to an hour.
    retried_within(
        disposition,
        Duration::from_secs(1800),
        Duration::from_secs(3600),
    );
}

#[tokio::test]
async fn a_failed_population_backs_off_by_its_attempts_then_is_given_up() {
    let fake = Fake::default();
    fake.0.lock().unwrap().populate = Some(|| CrmError::Contended);

    let first = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;
    retried_within(first, Duration::from_secs(15), Duration::from_secs(30));
    assert!(!fake.calls().contains(&"settle"));

    for _ in 2..MAX_ATTEMPTS {
        fake.service()
            .process(&delivered("buyer@example.com"), 1)
            .await;
    }
    let last = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;

    assert_eq!(last, PopulationDisposition::Done);
    assert_eq!(fake.0.lock().unwrap().attempts, MAX_ATTEMPTS);
    assert_eq!(
        fake.calls()
            .iter()
            .filter(|call| **call == "settle")
            .count(),
        1
    );
}

#[tokio::test]
async fn a_population_the_crm_refuses_is_dropped() {
    let fake = Fake::default();
    fake.0.lock().unwrap().populate = Some(|| CrmError::InvalidRequest("bad".into()));

    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;

    assert_eq!(disposition, PopulationDisposition::Done);
    assert!(fake.calls().contains(&"settle"));
    assert!(!fake.calls().contains(&"count_failure"));
}

#[tokio::test]
async fn a_superseded_historical_message_hands_its_hints_to_the_queued_one_without_populating() {
    let fake = Fake::default();
    fake.0.lock().unwrap().taken = PendingContact::Superseded;
    fake.0.lock().unwrap().record = Some(vec![None]);

    let history = PopulateCrmContactPayload {
        live_mail: false,
        ..contact("buyer@example.com")
    };
    let message = CrmPopulationMessage::Contact(CrmPopulationContact {
        uncoalesced: false,
        link_id: LINK,
        claim: CLAIM,
        contact: history.clone(),
    });
    let disposition = fake.service().process(&message, 1).await;

    assert_eq!(disposition, PopulationDisposition::Done);
    assert!(!fake.calls().contains(&"populate"));
    let state = fake.0.lock().unwrap();
    assert_eq!(state.recorded, [vec![history]]);
    assert!(state.sent.is_empty());
}

#[tokio::test]
async fn a_live_message_whose_entry_is_gone_recovers_stored_hints() {
    let fake = Fake::default();

    fake.service()
        .process(&delivered("buyer@example.com"), 1)
        .await;

    let state = fake.0.lock().unwrap();
    let [populated] = state.populated.as_slice() else {
        panic!("one population")
    };
    assert!(state.calls.contains(&"recover_hints"));
    assert_eq!(populated.last_at, at(100));
    assert!(!populated.is_sent);
    assert_eq!(populated.first_at, at(100));
}

#[tokio::test]
async fn a_direct_postcommit_message_keeps_the_normal_hint_fast_path() {
    let fake = Fake::default();
    fake.0.lock().unwrap().taken = PendingContact::Claimed(hints(900, true));
    super::requests::queue_contacts(&fake, LINK, vec![contact("buyer@example.com")])
        .await
        .unwrap();
    let message = fake.0.lock().unwrap().sent[0].1.clone();
    assert_eq!(
        fake.service().process(&message, 1).await,
        PopulationDisposition::Done
    );
    {
        let mut state = fake.0.lock().unwrap();
        assert_eq!(state.populated.len(), 1);
        assert_eq!(state.populated[0].last_at, at(100));
        state.populate = Some(|| CrmError::Contended);
    }
    retried_within(
        fake.service().process(&message, 1).await,
        Duration::from_secs(15),
        Duration::from_secs(30),
    );
    assert_eq!(
        fake.service().process(&message, MAX_DELIVERIES).await,
        PopulationDisposition::Done
    );
    fake.0.lock().unwrap().team = None;
    assert_eq!(
        fake.service().process(&message, 1).await,
        PopulationDisposition::Done
    );
    let state = fake.0.lock().unwrap();
    assert!(!state.calls.contains(&"recover_hints"));
    assert_eq!(state.attempts, 0);
    assert!(
        !state
            .calls
            .iter()
            .any(|call| ["take", "settle", "count_failure", "discard"].contains(call))
    );
}

#[tokio::test]
async fn a_legacy_message_without_an_entry_keeps_its_historical_authority() {
    let fake = Fake::default();
    let mut payload = contact("buyer@example.com");
    payload.live_mail = false;
    let message = CrmPopulationMessage::Contact(CrmPopulationContact {
        uncoalesced: false,
        link_id: LINK,
        claim: CLAIM,
        contact: payload.clone(),
    });
    assert_eq!(
        fake.service().process(&message, 1).await,
        PopulationDisposition::Done
    );
    let state = fake.0.lock().unwrap();
    assert!(!state.calls.contains(&"recover_hints"));
    assert_eq!(state.populated.len(), 1);
    assert!(!state.populated[0].live_mail);
    assert_eq!(state.populated[0].last_at, payload.last_at);
}

#[tokio::test]
async fn requests_made_during_a_run_get_one_new_message_or_wait_for_redelivery() {
    let fake = Fake::default();
    fake.0.lock().unwrap().settled = SettledContact::Handed(hints(1_000, false));

    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;

    assert_eq!(disposition, PopulationDisposition::Done);
    {
        let state = fake.0.lock().unwrap();
        let [(next, CrmPopulationMessage::Contact(handed))] = state.sent.as_slice() else {
            panic!("one handed message: {:?}", state.sent)
        };
        assert_eq!(handed.claim, *next);
        assert_ne!(handed.claim, CLAIM);
        assert_eq!(handed.contact.last_at, at(1_000));
    }

    let fake = Fake::default();
    fake.0.lock().unwrap().settled = SettledContact::Handed(hints(1_000, false));
    fake.fail("send");

    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;

    assert_eq!(disposition, PopulationDisposition::LeaveForRedelivery);
    let (claim, _) = fake.0.lock().unwrap().restored.expect("restored");
    assert_eq!(claim, CLAIM);
}

#[tokio::test]
async fn a_settle_whose_answer_is_lost_gives_any_hand_off_back_to_the_claim() {
    let fake = Fake::default();
    fake.fail("settle");

    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;

    // The settle may have handed the entry to a claim no message carries.
    assert_eq!(disposition, PopulationDisposition::LeaveForRedelivery);
    let state = fake.0.lock().unwrap();
    let (claim, _) = state.restored.expect("restored");
    assert_eq!(claim, CLAIM);
    assert!(state.sent.is_empty());
}

#[tokio::test]
async fn a_gone_mailbox_or_teamless_owner_ends_the_population_with_its_entry() {
    let fake = Fake::default();
    fake.0.lock().unwrap().link = None;
    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;
    assert_eq!(disposition, PopulationDisposition::Done);
    assert_eq!(fake.calls(), ["link", "discard"]);

    let fake = Fake::default();
    fake.0.lock().unwrap().team = None;
    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;
    assert_eq!(disposition, PopulationDisposition::Done);
    assert_eq!(fake.calls(), ["link", "team", "discard"]);
}

#[tokio::test]
async fn failed_cleanup_keeps_the_message_for_redelivery() {
    for mailbox_gone in [false, true] {
        let fake = Fake::default();
        if mailbox_gone {
            fake.0.lock().unwrap().link = None;
        } else {
            fake.0.lock().unwrap().team = None;
        }
        fake.fail("discard");
        assert_eq!(
            fake.service()
                .process(&delivered("buyer@example.com"), 1)
                .await,
            PopulationDisposition::LeaveForRedelivery
        );
        fake.0.lock().unwrap().faults.remove("discard");
        assert_eq!(
            fake.service()
                .process(&delivered("buyer@example.com"), 2)
                .await,
            PopulationDisposition::Done
        );
    }
}

#[tokio::test]
async fn a_history_page_checkpoints_only_after_every_contact_inside_a_team_slot() {
    let fake = Fake::default();
    fake.0.lock().unwrap().history = Some(EmailPolicyHistoryPage {
        mailbox: EmailContributionMailbox {
            link_id: LINK,
            email_address: "owner@example.com".into(),
        },
        cursor: EmailPolicyHistoryCursor::default(),
        contacts: ["first@example.org", "second@example.org"]
            .map(|address| EmailPolicyHistoryContact {
                address: address.into(),
                name: None,
            })
            .into(),
    });
    let message = CrmPopulationMessage::PolicyPage(page());

    assert_eq!(
        fake.service().process(&message, 1).await,
        PopulationDisposition::Done
    );
    assert_eq!(
        fake.calls(),
        [
            "team_slot",
            "hold",
            "history_page",
            "history_contact",
            "history_contact",
            "history_finish",
            "release"
        ]
    );

    let fake = Fake::default();
    fake.0.lock().unwrap().history = Some(EmailPolicyHistoryPage {
        mailbox: EmailContributionMailbox {
            link_id: LINK,
            email_address: "owner@example.com".into(),
        },
        cursor: EmailPolicyHistoryCursor::default(),
        contacts: vec![EmailPolicyHistoryContact {
            address: "first@example.org".into(),
            name: None,
        }],
    });
    fake.fail("history_contact");
    retried_within(
        fake.service().process(&message, 1).await,
        Duration::from_secs(15),
        Duration::from_secs(30),
    );
    assert!(!fake.calls().contains(&"history_finish"));
    // Deliveries count a busy team's refusals too, so a page is not given up
    // at the attempts a contact is.
    assert!(matches!(
        fake.service().process(&message, MAX_ATTEMPTS).await,
        PopulationDisposition::Retry { .. }
    ));
    assert_eq!(
        fake.service().process(&message, MAX_DELIVERIES).await,
        PopulationDisposition::Done
    );
}

#[tokio::test]
async fn postcommit_batches_merge_correspondents_without_claiming_pending_entries() {
    let fake = Fake::default();
    let first = PopulateCrmContactPayload {
        contact_name: Some("First".into()),
        first_at: at(50),
        ..contact("buyer@example.com")
    };
    let sent = PopulateCrmContactPayload {
        is_sent: true,
        last_at: at(300),
        contact_name: Some("Latest".into()),
        ..contact("buyer@example.com")
    };
    let history = PopulateCrmContactPayload {
        live_mail: false,
        ..first.clone()
    };
    let unnamed = PopulateCrmContactPayload {
        contact_name: Some(String::new()),
        ..contact("buyer@example.com")
    };
    queue_contacts(&fake, LINK, vec![first, sent, unnamed, history])
        .await
        .unwrap();

    let state = fake.0.lock().unwrap();
    assert_eq!(state.calls, ["send"]);
    assert_eq!(state.sent.len(), 2, "historical authority stays separate");
    let (_, CrmPopulationMessage::Contact(live)) = &state.sent[1] else {
        panic!("live contact")
    };
    assert!(live.uncoalesced);
    assert!(live.contact.live_mail);
    assert!(live.contact.is_sent);
    assert_eq!(live.contact.first_at, at(50));
    assert_eq!(live.contact.last_at, at(300));
    assert_eq!(live.contact.contact_name.as_deref(), Some("Latest"));
}

#[tokio::test]
async fn queue_acceptance_survives_a_lost_pending_confirmation() {
    let fake = Fake::default();
    fake.fail("confirm");
    fake.service()
        .requests
        .request(LINK, vec![contact("buyer@example.com")])
        .await
        .unwrap();
    assert_eq!(fake.calls(), ["record", "send", "confirm"]);
    assert_eq!(fake.0.lock().unwrap().sent.len(), 1);
}

#[tokio::test]
async fn a_superseded_live_request_recovers_stored_hints_before_acknowledging() {
    let fake = Fake::default();
    fake.0.lock().unwrap().taken = PendingContact::Superseded;
    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;
    assert_eq!(disposition, PopulationDisposition::Done);
    let state = fake.0.lock().unwrap();
    assert!(state.calls.contains(&"recover_hints"));
    assert!(state.calls.contains(&"settle"));
    assert!(state.recorded.is_empty());
    assert_eq!(state.populated.len(), 1);
}

#[tokio::test]
async fn live_population_for_promoted_shared_inbox_populates_each_enrolled_team() {
    let fake = Fake::default();
    let team_a = Uuid::from_u128(31);
    let team_b = Uuid::from_u128(32);
    {
        let mut s = fake.0.lock().unwrap();
        s.link_teams = Some(vec![team_a, team_b]);
        s.taken = PendingContact::Claimed(hints(900, true));
    }
    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 1)
        .await;
    assert_eq!(disposition, PopulationDisposition::Done);
    let state = fake.0.lock().unwrap();
    assert_eq!(state.populated_teams, vec![team_a, team_b]);
}

#[tokio::test]
async fn one_teams_retry_exhaustion_still_populates_healthy_sibling_teams() {
    let fake = Fake::default();
    let team_a = Uuid::from_u128(41);
    let team_b = Uuid::from_u128(42);
    {
        let mut s = fake.0.lock().unwrap();
        s.link_teams = Some(vec![team_a, team_b]);
        s.failing_teams.insert(team_a);
        s.taken = PendingContact::Claimed(hints(900, true));
        // Simulate attempt 5 already recorded so this failure hits MAX_ATTEMPTS (6).
        s.attempts = 5;
    }
    let disposition = fake
        .service()
        .process(&delivered("buyer@example.com"), 6)
        .await;
    assert_eq!(disposition, PopulationDisposition::Done);
    let state = fake.0.lock().unwrap();
    assert_eq!(
        state.populated_teams,
        vec![team_a, team_b],
        "healthy team_b must still be populated before settling team_a's gave_up"
    );
    let settle_idx = state
        .calls
        .iter()
        .position(|call| *call == "settle")
        .expect("claim must be settled after team_a exhausts retries");
    let populate_before_settle = state.calls[..settle_idx]
        .iter()
        .filter(|call| **call == "populate")
        .count();
    assert_eq!(
        populate_before_settle, 2,
        "both team population attempts must run before settle: {:?}",
        state.calls
    );
}
