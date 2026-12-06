use super::*;
use crate::domain::models::Bot;
use crate::domain::ports::MockBotRepo;
use uuid::Uuid;

const OWN: BotId = BotId::new_from_uuid(Uuid::from_u128(0x01));
const TEAM: BotId = BotId::new_from_uuid(Uuid::from_u128(0x02));
const OTHERS: BotId = BotId::new_from_uuid(Uuid::from_u128(0x03));
const NO_AGENT: BotId = BotId::new_from_uuid(Uuid::from_u128(0x04));
const MY_TEAM: Uuid = Uuid::from_u128(0x7EA);

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::parse_from_str("macro|me@example.com").unwrap()
}

fn owned(id: BotId, owner: BotOwner, has_agent: bool) -> Bot {
    Bot {
        id,
        kind: BotKind::Owned,
        owner: Some(owner),
        name: format!("agent {id}"),
        handle: "agent".to_string(),
        description: None,
        avatar_url: None,
        created_by: None,
        created_at: chrono::Utc::now(),
        updated_at: chrono::Utc::now(),
        deleted_at: None,
        has_agent,
    }
}

fn repo() -> MockBotRepo {
    let mut repo = MockBotRepo::new();
    repo.expect_get_bot().returning(|id| {
        let bot = match id {
            OWN => Some(owned(
                id,
                BotOwner::User {
                    user_id: "macro|me@example.com".to_string(),
                },
                true,
            )),
            TEAM => Some(owned(id, BotOwner::Team { team_id: MY_TEAM }, true)),
            OTHERS => Some(owned(
                id,
                BotOwner::User {
                    user_id: "macro|other@example.com".to_string(),
                },
                true,
            )),
            NO_AGENT => Some(owned(
                id,
                BotOwner::User {
                    user_id: "macro|me@example.com".to_string(),
                },
                false,
            )),
            id => bot_id::system_bot(id).map(|system| Bot {
                kind: BotKind::System,
                owner: None,
                name: system.name.to_string(),
                has_agent: system.has_agent,
                ..owned(id, BotOwner::Team { team_id: MY_TEAM }, false)
            }),
        };
        Box::pin(async move { Ok(bot) })
    });
    repo.expect_user_has_team()
        .returning(|_, team| Box::pin(async move { Ok(team == MY_TEAM) }));
    repo
}

async fn assignable(user: Option<&MacroUserIdStr<'static>>, bot: BotId) -> Option<bool> {
    BotRepoAgentAssignees::new(repo())
        .agent(user, bot)
        .await
        .unwrap()
        .map(|agent| agent.assignable)
}

#[tokio::test]
async fn own_team_and_session_system_agents_are_assignable() {
    let me = user();
    for bot in [OWN, TEAM, bot_id::MACRO_NEW_BOT_ID, bot_id::CODEX_BOT_ID] {
        assert_eq!(assignable(Some(&me), bot).await, Some(true), "{bot}");
    }
}

#[tokio::test]
async fn others_agents_are_known_but_not_assignable() {
    assert_eq!(assignable(Some(&user()), OTHERS).await, Some(false));
    assert_eq!(assignable(None, OWN).await, Some(false));
}

#[tokio::test]
async fn bots_without_sessions_deleted_and_unknown_agents_are_not_agents() {
    let me = user();
    let unknown = BotId::new_from_uuid(Uuid::from_u128(0x99));
    for bot in [NO_AGENT, bot_id::MACRO_AI_BOT_ID, unknown] {
        assert_eq!(assignable(Some(&me), bot).await, None, "{bot}");
    }
}
