use macro_db_migrator::MACRO_DB_MIGRATIONS;

use super::*;
use team_agents_core::models::{
    AgentName, AgentPicture, AgentPortrait, PortraitBackground, PortraitColour, PurchaseKey,
};
use team_agents_core::ports::TeamAgentManagers;

const TEAM: Uuid = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_00aa);

async fn insert_team(pool: &PgPool) {
    let macro_user_id = Uuid::from_u128(0x0193_a1b2_0000_7000_8000_0000_0000_0011);
    sqlx::query!(
        r#"
        INSERT INTO macro_user (id, username, email, stripe_customer_id)
        VALUES ($1, 'admin@example.com', 'admin@example.com', 'cus_admin')
        "#,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id) VALUES ('macro|admin@example.com', 'admin@example.com', $1)"#,
        macro_user_id,
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        "INSERT INTO team (id, name, owner_id) VALUES ($1, 'Agents', 'macro|admin@example.com')",
        TEAM,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn sam() -> NewAgentAccount {
    NewAgentAccount {
        user_id: MacroUserIdStr::parse_from_str("macro|sam-rivera-abc123@agents.macro.invalid")
            .unwrap()
            .into_owned(),
        email: "sam-rivera-abc123@agents.macro.invalid".to_owned(),
        team_id: TEAM,
        created_by: MacroUserIdStr::parse_from_str("macro|admin@example.com")
            .unwrap()
            .into_owned(),
        name: AgentName::try_new("Sam Rivera").unwrap(),
        avatar_url: None,
        persona_seed: PersonaSeed {
            creator_id: Some(
                MacroUserIdStr::parse_from_str("macro|admin@example.com")
                    .unwrap()
                    .into_owned(),
            ),
            name: "Sam Rivera".to_owned(),
            job_description: "Runs vendor relations.".to_owned(),
            personality: "Dry, direct, kind.".to_owned(),
            voice: None,
            portrait: None,
        },
        purchase_key: PurchaseKey::try_new("invite-1".to_owned()).unwrap(),
    }
}

/// The same invite again, as a retry builds it: a fresh account id, the
/// same purchase key.
fn sam_again() -> NewAgentAccount {
    NewAgentAccount {
        user_id: MacroUserIdStr::parse_from_str("macro|sam-rivera-def456@agents.macro.invalid")
            .unwrap()
            .into_owned(),
        email: "sam-rivera-def456@agents.macro.invalid".to_owned(),
        ..sam()
    }
}

async fn accounts(pool: &PgPool) -> i64 {
    sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM "User" WHERE email LIKE '%@agents.macro.invalid'"#
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_account_round_trips_and_is_marked_as_an_agent(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let account = sam();

    assert_eq!(
        repo.create_account(&account).await.unwrap(),
        CreatedAccount::Created
    );

    let stored = repo.get(&account.user_id).await.unwrap().unwrap();
    assert_eq!(stored.team_id, TEAM);
    assert_eq!(stored.persona_seed, account.persona_seed);
    assert_eq!(stored.created_by, Some(account.created_by.clone()));
    assert_eq!(
        repo.list_for_team(TEAM).await.unwrap(),
        vec![stored.clone()]
    );
    let is_agent: bool = sqlx::query_scalar!(
        r#"SELECT "isAgent" FROM "User" WHERE id = $1"#,
        account.user_id.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(is_agent);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_repeated_purchase_key_returns_the_first_agent_and_creates_no_account(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    repo.create_account(&sam()).await.unwrap();
    let first = repo.get(&sam().user_id).await.unwrap().unwrap();

    let repeated = repo.create_account(&sam_again()).await.unwrap();

    assert_eq!(repeated, CreatedAccount::AlreadyInvited(Box::new(first)));
    assert_eq!(accounts(&pool).await, 1);
    assert_eq!(repo.get(&sam_again().user_id).await.unwrap(), None);
    // Another invite, with its own key, is another agent.
    let other = NewAgentAccount {
        purchase_key: PurchaseKey::try_new("invite-2".to_owned()).unwrap(),
        ..sam_again()
    };
    assert_eq!(
        repo.create_account(&other).await.unwrap(),
        CreatedAccount::Created
    );
    assert_eq!(accounts(&pool).await, 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_double_click_creates_one_account(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let (first, second) = (sam(), sam_again());

    let (first, second) = tokio::join!(repo.create_account(&first), repo.create_account(&second));

    let mut outcomes = [first.unwrap(), second.unwrap()];
    outcomes.sort_by_key(|outcome| matches!(outcome, CreatedAccount::AlreadyInvited(_)));
    assert_eq!(outcomes[0], CreatedAccount::Created);
    assert!(matches!(outcomes[1], CreatedAccount::AlreadyInvited(_)));
    assert_eq!(accounts(&pool).await, 1);
    assert_eq!(repo.list_for_team(TEAM).await.unwrap().len(), 1);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_first_online_report_is_stamped_and_kept(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool);
    let account = sam();
    repo.create_account(&account).await.unwrap();
    assert_eq!(
        repo.get(&account.user_id)
            .await
            .unwrap()
            .unwrap()
            .first_online_at,
        None
    );

    repo.mark_online(&account.user_id).await.unwrap();
    let first = repo
        .get(&account.user_id)
        .await
        .unwrap()
        .unwrap()
        .first_online_at
        .expect("the first report is stamped");
    repo.mark_online(&account.user_id).await.unwrap();

    assert_eq!(
        repo.get(&account.user_id)
            .await
            .unwrap()
            .unwrap()
            .first_online_at,
        Some(first)
    );
    assert_eq!(
        repo.list_for_team(TEAM).await.unwrap()[0].first_online_at,
        Some(first)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_exits_in_the_united_states_until_its_country_is_changed(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool);
    let account = sam();
    repo.create_account(&account).await.unwrap();
    assert_eq!(
        repo.get(&account.user_id)
            .await
            .unwrap()
            .unwrap()
            .browser_country,
        ProxyCountry::US
    );

    repo.set_browser_country(&account.user_id, ProxyCountry::GB)
        .await
        .unwrap();

    assert_eq!(
        repo.list_for_team(TEAM).await.unwrap()[0].browser_country,
        ProxyCountry::GB
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn deleting_the_account_deletes_the_agent(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool);
    let account = sam();
    repo.create_account(&account).await.unwrap();

    repo.delete_account(&account.user_id).await.unwrap();

    assert_eq!(repo.get(&account.user_id).await.unwrap(), None);
    assert!(repo.list_for_team(TEAM).await.unwrap().is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn admission_facts_read_the_row_the_agent_flag_membership_and_creator(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let account = sam();
    repo.create_account(&account).await.unwrap();

    // Created, but not yet joined to the team.
    let facts = repo.account_facts(&account.user_id).await.unwrap().unwrap();
    assert_eq!(
        facts,
        AgentAccountFacts {
            team_id: TEAM,
            is_agent: true,
            member: false,
            created_by: Some(account.created_by.clone()),
            created_by_is_agent: false,
        }
    );

    sqlx::query!(
        "INSERT INTO team_user (team_id, user_id, team_role) VALUES ($1, $2, 'member')",
        TEAM,
        account.user_id.as_ref(),
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(
        repo.account_facts(&account.user_id)
            .await
            .unwrap()
            .unwrap()
            .member
    );

    // The creator marked as an agent is no responsible human.
    sqlx::query!(r#"UPDATE "User" SET "isAgent" = TRUE WHERE id = 'macro|admin@example.com'"#)
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        repo.account_facts(&account.user_id)
            .await
            .unwrap()
            .unwrap()
            .created_by_is_agent
    );

    let human = MacroUserIdStr::parse_from_str("macro|admin@example.com").unwrap();
    assert_eq!(repo.account_facts(&human).await.unwrap(), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn removing_an_agent_keeps_what_it_owns_and_its_key_stops_working(pool: PgPool) {
    use std::sync::Arc;

    use user_api_key_core::models::UserApiKey;
    use user_api_key_core::service::UserApiKeyServiceImpl;
    use user_api_key_outbound::pg_user_api_keys_repo::PgUserApiKeysRepo;
    use {user_api_key_core::ports::UserApiKeyService, user_api_key_core::ports::UserApiKeysRepo};

    use crate::agent_api_keys::UserApiKeys;
    use team_agents_core::ports::AgentApiKeys;

    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let account = sam();
    repo.create_account(&account).await.unwrap();
    let agent = account.user_id.as_ref();
    sqlx::query!(
        r#"INSERT INTO "Document" (id, name, owner, "fileType") VALUES ('0193a1b2-0000-7000-8000-0000000000d0', 'Vendor notes', $1, 'md')"#,
        agent,
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"
        INSERT INTO entity_access (entity_id, entity_type, source_id, source_type, access_level)
        VALUES ('0193a1b2-0000-7000-8000-0000000000d0', 'document', $1, 'team', 'edit')
        "#,
        TEAM.to_string(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let keys = Arc::new(UserApiKeyServiceImpl::new(PgUserApiKeysRepo::new(
        pool.clone(),
    )));
    let key = keys
        .create_key(&account.user_id, "Brain", None)
        .await
        .unwrap()
        .key;
    let lookup = PgUserApiKeysRepo::new(pool.clone());
    assert!(
        lookup
            .find_user_id_by_key(&UserApiKey::from_raw(key.clone()))
            .await
            .unwrap()
            .is_some()
    );

    UserApiKeys::new(keys)
        .revoke_all(&account.user_id)
        .await
        .unwrap();
    repo.remove_seat(&account.user_id).await.unwrap();

    assert_eq!(
        lookup
            .find_user_id_by_key(&UserApiKey::from_raw(key))
            .await
            .unwrap(),
        None
    );
    assert_eq!(repo.get(&account.user_id).await.unwrap(), None);
    assert_eq!(repo.account_facts(&account.user_id).await.unwrap(), None);
    let surviving = sqlx::query!(
        r#"
        SELECT (SELECT count(*) FROM "User" WHERE id = $1) AS "account!",
               (SELECT count(*) FROM "User"
                WHERE id = $1 AND "deactivatedAt" IS NOT NULL) AS "deactivated!",
               (SELECT count(*) FROM "Document"
                WHERE id = '0193a1b2-0000-7000-8000-0000000000d0' AND owner = $1) AS "document!",
               (SELECT count(*) FROM entity_access
                WHERE entity_id = '0193a1b2-0000-7000-8000-0000000000d0'
                  AND source_type = 'team') AS "team_share!"
        "#,
        agent,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (
            surviving.account,
            surviving.deactivated,
            surviving.document,
            surviving.team_share
        ),
        (1, 1, 1, 1)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_edit_changes_the_seed_and_the_names_and_picture_macro_shows(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let account = sam();
    repo.create_account(&account).await.unwrap();
    let profile = |pool: PgPool, user_id: String| async move {
        sqlx::query!(
            r#"
            SELECT u.name, u."firstName" AS first_name_on_user,
                   info.first_name, info.profile_picture
            FROM "User" u
            JOIN macro_user_info info ON info.macro_user_id = u.macro_user_id
            WHERE u.id = $1
            "#,
            user_id,
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };

    let renamed = TeamAgentProfileChange {
        name: Some(AgentName::try_new("Ada Lovelace").unwrap()),
        picture: Some(AgentPicture {
            url: Some("https://static.example.com/ada.png".to_owned()),
            portrait: None,
        }),
        job_description: None,
        voice: None,
    };
    assert!(
        repo.update_profile(&account.user_id, TEAM, &renamed)
            .await
            .unwrap()
    );

    let seed = repo
        .get(&account.user_id)
        .await
        .unwrap()
        .unwrap()
        .persona_seed;
    assert_eq!(seed.name, "Ada Lovelace");
    assert_eq!(seed.job_description, "Runs vendor relations.");
    assert_eq!(seed.creator_id, account.persona_seed.creator_id);
    let shown = profile(pool.clone(), account.user_id.as_ref().to_owned()).await;
    assert_eq!(shown.name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(shown.first_name_on_user.as_deref(), Some("Ada Lovelace"));
    assert_eq!(shown.first_name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(
        shown.profile_picture.as_deref(),
        Some("https://static.example.com/ada.png")
    );

    let rejobbed = TeamAgentProfileChange {
        name: None,
        picture: Some(AgentPicture {
            url: None,
            portrait: None,
        }),
        job_description: Some("Runs payroll.".to_owned()),
        voice: None,
    };
    assert!(
        repo.update_profile(&account.user_id, TEAM, &rejobbed)
            .await
            .unwrap()
    );
    let seed = repo
        .get(&account.user_id)
        .await
        .unwrap()
        .unwrap()
        .persona_seed;
    assert_eq!(seed.name, "Ada Lovelace");
    assert_eq!(seed.job_description, "Runs payroll.");
    let shown = profile(pool.clone(), account.user_id.as_ref().to_owned()).await;
    assert_eq!(shown.first_name.as_deref(), Some("Ada Lovelace"));
    assert_eq!(shown.profile_picture, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_generated_picture_stores_its_portrait_until_the_picture_changes(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let account = sam();
    repo.create_account(&account).await.unwrap();
    let teal_dunes = AgentPortrait {
        colour: PortraitColour::Teal,
        background: PortraitBackground::Dunes,
    };

    let drawn = TeamAgentProfileChange {
        name: None,
        picture: Some(AgentPicture {
            url: Some("https://static.example.com/drawn.png".to_owned()),
            portrait: Some(teal_dunes),
        }),
        job_description: None,
        voice: None,
    };
    assert!(
        repo.update_profile(&account.user_id, TEAM, &drawn)
            .await
            .unwrap()
    );
    let stored = repo.get(&account.user_id).await.unwrap().unwrap();
    assert_eq!(stored.persona_seed.portrait, Some(teal_dunes));
    assert_eq!(stored.persona_seed.name, "Sam Rivera");
    assert_eq!(repo.list_for_team(TEAM).await.unwrap(), vec![stored]);

    let renamed = TeamAgentProfileChange {
        name: Some(AgentName::try_new("Ada Lovelace").unwrap()),
        picture: None,
        job_description: None,
        voice: None,
    };
    repo.update_profile(&account.user_id, TEAM, &renamed)
        .await
        .unwrap();
    let seed = repo
        .get(&account.user_id)
        .await
        .unwrap()
        .unwrap()
        .persona_seed;
    assert_eq!(seed.portrait, Some(teal_dunes));

    let uploaded = TeamAgentProfileChange {
        name: None,
        picture: Some(AgentPicture {
            url: Some("https://static.example.com/photo.png".to_owned()),
            portrait: None,
        }),
        job_description: None,
        voice: None,
    };
    repo.update_profile(&account.user_id, TEAM, &uploaded)
        .await
        .unwrap();
    let seed = repo
        .get(&account.user_id)
        .await
        .unwrap()
        .unwrap()
        .persona_seed;
    assert_eq!(seed.portrait, None);
    assert_eq!(seed.name, "Ada Lovelace");
    let stored_keys: serde_json::Value = sqlx::query_scalar!(
        "SELECT persona_seed FROM team_agents WHERE user_id = $1",
        account.user_id.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored_keys.get("portrait"), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_invite_seed_keeps_its_portrait(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let account = NewAgentAccount {
        avatar_url: Some("https://static.example.com/drawn.png".to_owned()),
        persona_seed: PersonaSeed {
            portrait: Some(AgentPortrait {
                colour: PortraitColour::Magenta,
                background: PortraitBackground::Orbit,
            }),
            ..sam().persona_seed
        },
        ..sam()
    };
    repo.create_account(&account).await.unwrap();

    let stored = repo.get(&account.user_id).await.unwrap().unwrap();
    assert_eq!(stored.persona_seed, account.persona_seed);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_edit_of_another_teams_or_a_removed_agent_changes_nothing(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let account = sam();
    repo.create_account(&account).await.unwrap();
    let rename = TeamAgentProfileChange {
        name: Some(AgentName::try_new("Ada Lovelace").unwrap()),
        picture: None,
        job_description: None,
        voice: None,
    };

    assert!(
        !repo
            .update_profile(&account.user_id, Uuid::from_u128(7), &rename)
            .await
            .unwrap()
    );
    repo.remove_seat(&account.user_id).await.unwrap();
    assert!(
        !repo
            .update_profile(&account.user_id, TEAM, &rename)
            .await
            .unwrap()
    );

    let name: Option<String> = sqlx::query_scalar!(
        r#"SELECT name FROM "User" WHERE id = $1"#,
        account.user_id.as_ref()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(name.as_deref(), Some("Sam Rivera"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_agent_is_managed_by_its_inviter_only_while_they_are_on_its_team(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    repo.create_account(&sam()).await.unwrap();
    let admin = MacroUserIdStr::parse_from_str("macro|admin@example.com")
        .unwrap()
        .into_owned();
    sqlx::query!(
        "INSERT INTO team_user (user_id, team_id, team_role) VALUES ($1, $2, 'owner')",
        admin.as_ref(),
        TEAM,
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        repo.manager(&sam().user_id).await.unwrap(),
        TeamAgentManager::ManagedBy(admin.clone())
    );
    assert_eq!(
        repo.manager(&admin).await.unwrap(),
        TeamAgentManager::NotATeammate
    );

    sqlx::query!("DELETE FROM team_user WHERE user_id = $1", admin.as_ref())
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        repo.manager(&sam().user_id).await.unwrap(),
        TeamAgentManager::Unmanaged
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_voice_edit_replaces_the_seeds_voice_only(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgTeamAgentsRepo::new(pool.clone());
    let account = sam();
    repo.create_account(&account).await.unwrap();

    let revoiced = TeamAgentProfileChange {
        name: None,
        picture: None,
        job_description: None,
        voice: Some(VoiceModel::parse("aura-2-orion-en").unwrap()),
    };
    assert!(
        repo.update_profile(&account.user_id, TEAM, &revoiced)
            .await
            .unwrap()
    );

    let seed = repo
        .get(&account.user_id)
        .await
        .unwrap()
        .unwrap()
        .persona_seed;
    assert_eq!(
        seed.voice,
        Some(VoiceModel::parse("aura-2-orion-en").unwrap())
    );
    assert_eq!(seed.name, "Sam Rivera");
    assert_eq!(seed.job_description, "Runs vendor relations.");
}
