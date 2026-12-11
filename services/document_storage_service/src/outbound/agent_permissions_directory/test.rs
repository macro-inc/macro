use agent_permissions_core::ports::AgentDirectory;
use bot_id::BotId;
use bots_core::models::{Agent, AgentChannelScope, AgentMcpServers, Bot, BotKind, HarnessId};
use bots_core::ports::{BotError, MockBotService};
use bots_core::testing::TeamAgentHarnesses;

use macro_user_id::user_id::MacroUserIdStr;
use macro_uuid::Uuid;

use super::BotsPermissionDirectory;

fn person() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|person@example.com").unwrap()
}

fn agent(id: BotId, harness_id: Option<HarnessId>) -> Agent {
    Agent {
        bot: Bot {
            id,
            kind: BotKind::Owned,
            owner: None,
            name: "Agent".to_owned(),
            handle: "agent".to_owned(),
            description: None,
            avatar_url: None,
            created_by: None,
            created_at: chrono::DateTime::UNIX_EPOCH,
            updated_at: chrono::DateTime::UNIX_EPOCH,
            deleted_at: None,
            has_agent: true,
        },
        instructions: String::new(),
        harness: if harness_id.is_some() {
            "macrod"
        } else {
            "in-memory"
        }
        .to_owned(),
        harness_id,
        default_model: "default".to_owned(),
        channel_scope: AgentChannelScope::All,
        channel_ids: Vec::new(),
        mcp: AgentMcpServers::OwnerConnections,
        auto_accept_permissions: None,
        is_coding: false,
        stopped_reason: None,
    }
}

/// A bots service that manages exactly `agent`.
fn bots(managed: Agent) -> MockBotService {
    let mut bots = MockBotService::new();
    bots.expect_manageable_agent().returning(move |_, id| {
        let managed = managed.clone();
        Box::pin(async move {
            if id == managed.bot.id {
                Ok(managed)
            } else {
                Err(BotError::NotFound(id.to_string()))
            }
        })
    });
    bots
}

#[tokio::test]
async fn an_agent_the_person_manages_is_usable() {
    let id = BotId::new_from_uuid(Uuid::now_v7());
    let ordinary = HarnessId::new_from_uuid(Uuid::now_v7());
    let directory = BotsPermissionDirectory::new(
        bots(agent(id, Some(ordinary))),
        TeamAgentHarnesses::default(),
    );
    assert!(directory.usable(&person(), id).await.unwrap());
}

#[tokio::test]
async fn an_agent_in_macro_is_usable() {
    let id = BotId::new_from_uuid(Uuid::now_v7());
    let directory =
        BotsPermissionDirectory::new(bots(agent(id, None)), TeamAgentHarnesses::default());
    assert!(directory.usable(&person(), id).await.unwrap());
}

/// An agent teammate is a member people message, not an agent: whatever
/// runs on its computer has no permissions policy.
#[tokio::test]
async fn an_agent_on_an_agent_teammates_computer_is_not_usable() {
    let id = BotId::new_from_uuid(Uuid::now_v7());
    let teammate_computer = HarnessId::new_from_uuid(Uuid::now_v7());
    let directory = BotsPermissionDirectory::new(
        bots(agent(id, Some(teammate_computer))),
        TeamAgentHarnesses(vec![teammate_computer]),
    );
    assert!(!directory.usable(&person(), id).await.unwrap());
}

#[tokio::test]
async fn an_agent_the_person_cannot_manage_is_not_usable() {
    let id = BotId::new_from_uuid(Uuid::now_v7());
    let other = BotId::new_from_uuid(Uuid::now_v7());
    let directory =
        BotsPermissionDirectory::new(bots(agent(other, None)), TeamAgentHarnesses::default());
    assert!(!directory.usable(&person(), id).await.unwrap());
}
