//! The agent's own-costs read over MacroDB, as the auth service composes it:
//! the team agents repository, the creators' rollout and AI billing's usage
//! reader.

use agent_credentials::rollout::PgAgentCreators;
use ai_billing_outbound::PgUsageReader;
use entity_access_core::models::EntityType;
use entity_access_core::models::{EntityAccessReceipt, MemberTeamRole};
use feature_flags_core::{FeatureFlags, FlagSnapshot, FlagValue};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::cowlike::CowLike;
use macro_user_id::user_id::MacroUserIdStr;
use rootcause::Report;
use sqlx::PgPool;

use team_agents_core::models::TeamAgentError;
use team_agents_core::own_costs::{AgentOwnCosts, TeamAgentOwnCostReads};
use team_agents_core::service::AGENT_TEAMMATES_FLAG;

use crate::billing_model_costs::BillingAgentModelCosts;
use crate::pg_team_agents_repo::PgTeamAgentsRepo;

const TEAM: &str = "0193a1b2-0000-7000-8000-0000000000aa";
const OTHER_TEAM: &str = "0193a1b2-0000-7000-8000-0000000000bb";
const ADA: &str = "macro|ada@agents.macro.invalid";
const BO: &str = "macro|bo@agents.macro.invalid";
const PERSON: &str = "macro|person@example.com";

struct Flags(bool);

impl FeatureFlags for Flags {
    async fn load(&self, _: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, Report> {
        Ok(FlagSnapshot::new([(
            AGENT_TEAMMATES_FLAG.to_owned(),
            FlagValue::Boolean(self.0),
        )]))
    }
}

type Reads =
    AgentOwnCosts<PgTeamAgentsRepo, PgAgentCreators, Flags, BillingAgentModelCosts<PgUsageReader>>;

fn reads(pool: &PgPool, enabled: bool) -> Reads {
    AgentOwnCosts::new(
        PgTeamAgentsRepo::new(pool.clone()),
        PgAgentCreators::new(pool.clone()),
        Some(Flags(enabled)),
        BillingAgentModelCosts(PgUsageReader::new(pool.clone())),
    )
}

fn receipt(user: &str, team: &str) -> EntityAccessReceipt<MemberTeamRole> {
    EntityAccessReceipt::dangerously_assert_authenticated_user(
        MacroUserIdStr::parse_from_str(user).unwrap().into_owned(),
        team,
        EntityType::Team,
    )
}

#[sqlx::test(fixtures("test/own_costs.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_reads_its_own_costs(pool: PgPool) {
    let costs = reads(&pool, true)
        .own_costs(receipt(ADA, TEAM))
        .await
        .unwrap();

    assert_eq!(
        (costs.today.model_cost_cents, costs.today.counted_cost_cents),
        (100, 100)
    );
    assert_eq!(
        (
            costs.last7_days.model_cost_cents,
            costs.last7_days.counted_cost_cents
        ),
        (350, 100)
    );
    assert_eq!(
        (
            costs.last30_days.model_cost_cents,
            costs.last30_days.counted_cost_cents
        ),
        (750, 500)
    );
    assert_eq!(costs.days.len(), 30);
    assert_eq!(
        costs
            .days
            .iter()
            .map(|day| day.model_cost_cents)
            .sum::<i64>(),
        750
    );
}

#[sqlx::test(fixtures("test/own_costs.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn another_agent_reads_only_its_own(pool: PgPool) {
    let costs = reads(&pool, true)
        .own_costs(receipt(BO, TEAM))
        .await
        .unwrap();

    assert_eq!(costs.today.model_cost_cents, 700);
    assert_eq!(costs.last30_days.model_cost_cents, 700);
}

#[sqlx::test(fixtures("test/own_costs.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_with_another_teams_receipt_reads_nothing(pool: PgPool) {
    let refused = reads(&pool, true).own_costs(receipt(ADA, OTHER_TEAM)).await;

    assert!(matches!(refused, Err(TeamAgentError::NotFound)));
}

#[sqlx::test(fixtures("test/own_costs.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn a_person_is_not_an_agent(pool: PgPool) {
    let refused = reads(&pool, true).own_costs(receipt(PERSON, TEAM)).await;

    assert!(matches!(refused, Err(TeamAgentError::NotFound)));
}

#[sqlx::test(fixtures("test/own_costs.sql"), migrator = "MACRO_DB_MIGRATIONS")]
async fn nothing_is_read_outside_the_creators_rollout(pool: PgPool) {
    let refused = reads(&pool, false).own_costs(receipt(ADA, TEAM)).await;

    assert!(matches!(refused, Err(TeamAgentError::NotEnabled)));
}
