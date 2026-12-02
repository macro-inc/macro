use std::sync::Mutex;

use agent_credentials::FakeAgentCreators;
use chrono::TimeZone;
use hosted_runtimes::domain::ids::ComputerId;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use usage_ledger::domain::models::{Pool, RecordError, RecordedUsage};
use uuid::Uuid;

use super::*;

const TEAM: Uuid = Uuid::from_u128(0x7ea);

fn user(id: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str(id).unwrap().into_owned()
}

/// The uses recorded; a repeated key is one event, as in the ledger.
#[derive(Default)]
struct Ledger(Mutex<Vec<NewUsage>>);

impl UsageLedger for Ledger {
    async fn record(&self, usage: NewUsage) -> Result<RecordedUsage, RecordError> {
        let mut recorded = self.0.lock().unwrap();
        let replayed = recorded
            .iter()
            .any(|seen| seen.key.event_id() == usage.key.event_id());
        let id = usage.key.event_id();
        if !replayed {
            recorded.push(usage);
        }
        Ok(RecordedUsage {
            id,
            cost_micros: 3500,
            price_micros: 3500,
            billable: true,
            pool: Pool::TeammateBill,
            replayed,
        })
    }
}

fn computer(id: u128, agent: &str) -> TeammateComputer {
    TeammateComputer {
        computer_id: ComputerId::new_from_uuid(Uuid::from_u128(id)),
        team_id: TEAM,
        agent: user(agent),
    }
}

#[tokio::test]
async fn each_awake_minute_is_billed_once_to_the_agents_creator() {
    let mut creators = FakeAgentCreators::default();
    creators.set(
        user("macro|ada@agents.macro.invalid"),
        user("macro|owner@example.com"),
    );
    let meter = LedgerAwakeMeter {
        ledger: Ledger::default(),
        creators,
    };
    let noon = Utc.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap();
    let ada = [computer(1, "macro|ada@agents.macro.invalid")];

    // Two replicas' passes in one minute, then the next minute.
    meter.awake(noon, &ada).await.unwrap();
    meter.awake(noon, &ada).await.unwrap();
    meter
        .awake(noon + chrono::Duration::minutes(1), &ada)
        .await
        .unwrap();

    let recorded = meter.ledger.0.lock().unwrap();
    assert_eq!(recorded.len(), 2);
    let first = &recorded[0];
    assert_eq!(
        (
            first.sku,
            first.quantity,
            first.occurred_at,
            first.team_id,
            first.user_id.as_ref(),
            first.agent_user_id.as_ref().map(|agent| agent.as_ref()),
            first.entity.entity_type,
            first.entity.entity_id.as_str(),
        ),
        (
            Sku::ComputerTimeStandard,
            1,
            noon,
            Some(TEAM),
            "macro|owner@example.com",
            Some("macro|ada@agents.macro.invalid"),
            EntityType::Computer,
            ada[0].computer_id.to_string().as_str(),
        )
    );
    assert_eq!(
        minute_key(&ada[0], noon),
        format!("computer:{}:2026-12-02T12:00:00Z", ada[0].computer_id)
    );
}

#[tokio::test]
async fn an_agent_with_no_seat_fails_the_minute_and_the_rest_are_still_billed() {
    let mut creators = FakeAgentCreators::default();
    creators.set(
        user("macro|ada@agents.macro.invalid"),
        user("macro|owner@example.com"),
    );
    let meter = LedgerAwakeMeter {
        ledger: Ledger::default(),
        creators,
    };
    let noon = Utc.with_ymd_and_hms(2026, 12, 2, 12, 0, 0).unwrap();
    let computers = [
        computer(1, "macro|ada@agents.macro.invalid"),
        computer(2, "macro|gone@agents.macro.invalid"),
    ];

    let error = meter.awake(noon, &computers).await.unwrap_err();
    assert!(
        format!("{error}").contains("1 of 2 awake minutes were not billed"),
        "{error}"
    );
    assert_eq!(meter.ledger.0.lock().unwrap().len(), 1);
}
