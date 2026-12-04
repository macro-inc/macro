use super::*;

const PROMPTER: &str = "macro|agent-session-prompter@example.com";

/// Following a session records each person once, whoever owns it, and
/// touches neither access nor history: listing it is Soup's job, and who may
/// read it stays with `entity_access`.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn following_records_each_person_once_and_grants_nothing(pool: PgPool) {
    let repo = test_repo(&pool);
    let bot_id = create_test_bot(&pool).await;
    insert_user(&pool, PROMPTER).await;
    let session = create_session(&repo, new_session(bot_id, None, None)).await;
    let access = || async {
        sqlx::query!(
            r#"
            SELECT source_id, access_level::text AS "access_level!"
            FROM entity_access
            WHERE entity_id = $1
            ORDER BY source_id
            "#,
            session.id.as_uuid(),
        )
        .fetch_all(&pool)
        .await
        .expect("read the session's grants")
        .into_iter()
        .map(|row| (row.source_id, row.access_level))
        .collect::<Vec<_>>()
    };
    let history = || async {
        sqlx::query_scalar!(
            r#"SELECT "userId" FROM "UserHistory" WHERE "itemId" = $1 ORDER BY "userId""#,
            session.id.as_uuid().to_string(),
        )
        .fetch_all(&pool)
        .await
        .expect("read the session's history")
    };
    let access_before = access().await;
    let history_before = history().await;

    for user in [PROMPTER, PROMPTER, OWNER] {
        repo.add_follower(session.id, &user_id(user)).await.unwrap();
    }

    let followers = sqlx::query_scalar!(
        "SELECT user_id FROM agent_session_follower WHERE agent_session_id = $1 ORDER BY user_id",
        session.id.as_uuid(),
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(followers, vec![OWNER.to_string(), PROMPTER.to_string()]);
    assert_eq!(access().await, access_before);
    assert_eq!(history().await, history_before);
}

async fn followers(pool: &PgPool, session: AgentSessionId) -> Vec<String> {
    sqlx::query_scalar!(
        "SELECT user_id FROM agent_session_follower WHERE agent_session_id = $1 ORDER BY user_id",
        session.as_uuid(),
    )
    .fetch_all(pool)
    .await
    .expect("read the session's followers")
}

/// A session a task assignment opens, by a person, by an agent for a person,
/// or by a task inheriting a Project's agents, is hidden like any thread
/// session but followed by its owner from creation, which lists it for them.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_assignment_session_is_followed_by_its_owner_from_creation(pool: PgPool) {
    use trigger_context::TriggerOrigin;
    use trigger_context::origin::{AgentActor, Caller, Lineage};

    let repo = test_repo(&pool);
    let bot_id = create_test_bot(&pool).await;
    let person = Caller::Person {
        user: user_id(OWNER),
    };
    let agent = Caller::Agent(AgentActor {
        bot: bot_id,
        on_behalf_of: user_id(OWNER),
        lineage: Lineage::Unattributed,
    });
    let task = macro_uuid::generate_uuid_v7().to_string();
    let cases = [
        (
            "assigned by a person",
            TriggerOrigin::TaskAssigned {
                by: person.clone(),
                task: task.clone(),
            },
        ),
        (
            "assigned by an agent for a person",
            TriggerOrigin::TaskAssigned {
                by: agent.clone(),
                task: task.clone(),
            },
        ),
        (
            "inherited from a project",
            TriggerOrigin::ProjectInherited {
                by: person,
                task,
                project: macro_uuid::generate_uuid_v7(),
            },
        ),
    ];
    for (name, origin) in cases {
        let (_channel, thread, message) = insert_originating_thread_fixture(&pool).await;
        let session = create_session(
            &repo,
            CreateAgentSessionParams {
                origin,
                ..new_session(bot_id, Some(thread), Some(message))
            },
        )
        .await;

        assert_eq!(session.visibility, SessionVisibility::Hidden, "{name}");
        assert_eq!(
            followers(&pool, session.id).await,
            vec![OWNER.to_string()],
            "{name}"
        );
    }
}

/// A session a mention in a thread opens is followed by its owner from
/// creation when the agent is the owner's own, which lists it for them. A
/// mention of a team agent, a system bot or someone else's agent stays hidden
/// and unfollowed: its thread is where it is read, until someone prompts it
/// from the session.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_mention_session_is_followed_only_when_the_agent_is_the_owners_own(pool: PgPool) {
    let repo = test_repo(&pool);
    let someone_elses_bot = create_test_bot(&pool).await;
    let team_bot = create_team_bot(&pool).await;
    let own_bot = PgBotsRepo::new(pool.clone())
        .create_owned_bot(
            BotOwner::User {
                user_id: OWNER.to_string(),
            },
            user_id(OWNER),
            CreateBotRequest {
                team_id: None,
                name: "Own Agent".to_string(),
                handle: format!("own-agent-{}", macro_uuid::generate_uuid_v7()),
                description: None,
                avatar_url: None,
                has_agent: None,
            },
        )
        .await
        .expect("create the owner's bot")
        .id;

    for (name, bot, expected) in [
        ("the owner's own agent", own_bot, vec![OWNER.to_string()]),
        ("someone else's agent", someone_elses_bot, vec![]),
        ("a team agent", team_bot, vec![]),
        ("a system bot", bot_id::MACRO_NEW_BOT_ID, vec![]),
    ] {
        let (_channel, thread, message) = insert_originating_thread_fixture(&pool).await;
        let session = create_session(
            &repo,
            CreateAgentSessionParams {
                origin: trigger_context::TriggerOrigin::Mentioned {
                    by: trigger_context::origin::Caller::Person {
                        user: user_id(OWNER),
                    },
                    message_id: message,
                },
                ..new_session(bot, Some(thread), Some(message))
            },
        )
        .await;

        assert_eq!(session.visibility, SessionVisibility::Hidden, "{name}");
        assert_eq!(followers(&pool, session.id).await, expected, "{name}");
    }
}
