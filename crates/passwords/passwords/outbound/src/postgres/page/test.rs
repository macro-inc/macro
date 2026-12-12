use super::*;
use crate::postgres::test::folder_fixture;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::{cowlike::CowLike, user_id::MacroUserIdStr};

async fn item(repository: &PgRepository, base: &Record, name: &str, kind: ItemKind) -> Record {
    let mut item = base.clone();
    item.metadata.id = ItemId(Uuid::now_v7());
    item.metadata.name = name.into();
    item.metadata.kind = kind;
    item.revision = 0;
    repository.save(&item, None).await.expect("item");
    repository
        .get(item.metadata.team_id, item.metadata.id)
        .await
        .expect("stored item")
}

fn query(search: &str, limit: u16, cursor: Option<ItemCursor>) -> PageQuery {
    PageQuery {
        search: search.into(),
        kinds: vec![],
        folders: None,
        favorites_only: false,
        managed_only: false,
        limit,
        cursor,
    }
}

fn names(rows: &[RankedRecord]) -> Vec<&str> {
    rows.iter()
        .map(|row| row.record.metadata.name.as_str())
        .collect()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn pages_run_by_name_and_resume_after_the_last_row(pool: PgPool) {
    let (repository, actor, record) = folder_fixture(pool).await;
    let team = record.metadata.team_id;
    item(&repository, &record, "Charlie", ItemKind::Login).await;
    item(&repository, &record, "alpha", ItemKind::Login).await;
    item(&repository, &record, "Bravo", ItemKind::Login).await;

    let first = repository
        .page(&actor, team, &query("", 2, None))
        .await
        .expect("first page");
    assert_eq!(names(&first), ["alpha", "Bravo"]);
    assert_eq!(
        first[1].position,
        ItemCursor::Name {
            name: "bravo".into(),
            id: first[1].record.metadata.id.0,
        }
    );
    let second = repository
        .page(&actor, team, &query("", 2, Some(first[1].position.clone())))
        .await
        .expect("second page");
    assert_eq!(names(&second), ["Charlie", "literal %_\\ Login"]);
    let last = repository
        .page(
            &actor,
            team,
            &query("", 2, Some(second[1].position.clone())),
        )
        .await
        .expect("past the end");
    assert!(last.is_empty());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn search_pages_keep_their_ranking_when_the_item_a_page_ended_on_changes(pool: PgPool) {
    let (repository, actor, record) = folder_fixture(pool).await;
    let team = record.metadata.team_id;
    item(&repository, &record, "Google", ItemKind::Login).await;
    item(&repository, &record, "Google Drive", ItemKind::Login).await;
    item(&repository, &record, "Gogle typo", ItemKind::Login).await;
    item(&repository, &record, "Stripe", ItemKind::Login).await;

    let whole = repository
        .page(&actor, team, &query("google", 500, None))
        .await
        .expect("one page");
    // Containing the search first (newest first among equals), then resembling it.
    assert_eq!(names(&whole), ["Google", "Google Drive", "Gogle typo"]);

    let first = repository
        .page(&actor, team, &query("google", 1, None))
        .await
        .expect("first page");
    assert_eq!(names(&first), ["Google"]);
    // The item the page ended on is renamed out of the search; the next page
    // resumes from the rank the cursor carries, not from the item.
    let mut renamed = first[0].record.clone();
    renamed.metadata.name = "Elsewhere".into();
    repository
        .save(&renamed, Some(renamed.metadata.version))
        .await
        .expect("rename");
    let mut rest = Vec::new();
    let mut cursor = Some(first[0].position.clone());
    loop {
        let page = repository
            .page(&actor, team, &query("google", 1, cursor))
            .await
            .expect("next page");
        let Some(last) = page.last() else { break };
        cursor = Some(last.position.clone());
        rest.extend(names(&page).into_iter().map(String::from));
    }
    assert_eq!(rest, ["Google Drive", "Gogle typo"]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn filters_keep_kinds_folders_favorites_and_managed_items(pool: PgPool) {
    let (repository, owner, record) = folder_fixture(pool.clone()).await;
    let team = record.metadata.team_id;
    let folder = Folder {
        id: Uuid::now_v7(),
        team_id: team,
        name: "Work".into(),
        parent_id: None,
    };
    repository.save_folder(&folder).await.expect("folder");
    let card = item(&repository, &record, "Card", ItemKind::Card).await;
    let mut filed = item(&repository, &record, "Filed", ItemKind::Login).await;
    filed.metadata.folder_id = Some(folder.id);
    repository
        .save(&filed, Some(filed.metadata.version))
        .await
        .expect("file it");
    repository
        .set_favorite(&owner, team, card.metadata.id, true)
        .await
        .expect("star");

    let kinds = repository
        .page(
            &owner,
            team,
            &PageQuery {
                kinds: vec![ItemKind::Card],
                ..query("", 50, None)
            },
        )
        .await
        .expect("kinds");
    assert_eq!(names(&kinds), ["Card"]);
    let filed_only = repository
        .page(
            &owner,
            team,
            &PageQuery {
                folders: Some(vec![folder.id]),
                ..query("", 50, None)
            },
        )
        .await
        .expect("folder");
    assert_eq!(names(&filed_only), ["Filed"]);
    let favorites = repository
        .page(
            &owner,
            team,
            &PageQuery {
                favorites_only: true,
                ..query("", 50, None)
            },
        )
        .await
        .expect("favorites");
    assert_eq!(names(&favorites), ["Card"]);

    // A member sees the team-shared item but manages none of the owner's.
    let member = Actor {
        user_id: MacroUserIdStr::parse_from_str("macro|member@example.test")
            .expect("fixture")
            .into_owned(),
    };
    let account = Uuid::now_v7();
    sqlx::query!("INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES($1,'member@example.test','member@example.test',$2)",account,format!("fixture-{account}"))
        .execute(&pool).await.expect("account");
    sqlx::query!(
        r#"INSERT INTO "User"(id,email,macro_user_id) VALUES($1,'member@example.test',$2)"#,
        member.user_id.as_ref(),
        account
    )
    .execute(&pool)
    .await
    .expect("user");
    sqlx::query!(
        "INSERT INTO team_user(user_id,team_id,team_role) VALUES($1,$2,'member')",
        member.user_id.as_ref(),
        team.0
    )
    .execute(&pool)
    .await
    .expect("membership");
    let mut shared = card.clone();
    shared.grants = vec![Grant {
        kind: GranteeKind::Team,
        id: team.0.to_string(),
        permission: Permission::View,
    }];
    repository
        .save(&shared, Some(shared.metadata.version))
        .await
        .expect("share");

    let visible = repository
        .page(&member, team, &query("", 50, None))
        .await
        .expect("member page");
    assert_eq!(names(&visible), ["Card"]);
    let managed = repository
        .page(
            &member,
            team,
            &PageQuery {
                managed_only: true,
                ..query("", 50, None)
            },
        )
        .await
        .expect("managed");
    assert!(managed.is_empty());
    let owner_managed = repository
        .page(
            &owner,
            team,
            &PageQuery {
                managed_only: true,
                ..query("", 50, None)
            },
        )
        .await
        .expect("owner managed");
    assert_eq!(
        names(&owner_managed),
        ["Card", "Filed", "literal %_\\ Login"]
    );

    // An agent owned by the non-admin member creates a private item (owner User Edit + Agent Edit).
    // The member owns that agent so they see and manage it (including managed_only, list, matching),
    // even if their explicit User grant is later removed; another non-admin teammate never sees it.
    let agent_id = MacroUserIdStr::parse_from_str("macro|member-agent@example.test")
        .expect("fixture")
        .into_owned();
    let agent_account = Uuid::now_v7();
    sqlx::query!("INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES($1,'member-agent@example.test','member-agent@example.test',$2)", agent_account, format!("fixture-{agent_account}"))
        .execute(&pool).await.expect("agent account");
    sqlx::query!(
        r#"INSERT INTO "User"(id,email,macro_user_id,"isAgent") VALUES($1,'member-agent@example.test',$2,true)"#,
        agent_id.as_ref(),
        agent_account
    )
    .execute(&pool)
    .await
    .expect("agent user");
    sqlx::query!(
        "INSERT INTO team_agents(user_id,team_id,created_by,persona_seed) VALUES($1,$2,$3,'{}'::jsonb)",
        agent_id.as_ref(),
        team.0,
        member.user_id.as_ref()
    )
    .execute(&pool)
    .await
    .expect("team agent");

    let other_member = Actor {
        user_id: MacroUserIdStr::parse_from_str("macro|other-member@example.test")
            .expect("fixture")
            .into_owned(),
    };
    let other_account = Uuid::now_v7();
    sqlx::query!("INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES($1,'other-member@example.test','other-member@example.test',$2)", other_account, format!("fixture-{other_account}"))
        .execute(&pool).await.expect("other account");
    sqlx::query!(
        r#"INSERT INTO "User"(id,email,macro_user_id) VALUES($1,'other-member@example.test',$2)"#,
        other_member.user_id.as_ref(),
        other_account
    )
    .execute(&pool)
    .await
    .expect("other user");
    sqlx::query!(
        "INSERT INTO team_user(user_id,team_id,team_role) VALUES($1,$2,'member')",
        other_member.user_id.as_ref(),
        team.0
    )
    .execute(&pool)
    .await
    .expect("other membership");

    let mut agent_item = card.clone();
    agent_item.metadata.id = ItemId(Uuid::now_v7());
    agent_item.metadata.name = "Agent Secret".into();
    agent_item.metadata.kind = ItemKind::Login;
    agent_item.metadata.folder_id = None;
    agent_item.user_id = agent_id.clone();
    agent_item.revision = 0;
    agent_item.grants = vec![
        Grant {
            kind: GranteeKind::User,
            id: member.user_id.to_string(),
            permission: Permission::Edit,
        },
        Grant {
            kind: GranteeKind::Agent,
            id: agent_id.to_string(),
            permission: Permission::Edit,
        },
    ];
    repository
        .save(&agent_item, None)
        .await
        .expect("agent item");

    assert_eq!(
        repository
            .agent_owner(team, &agent_id)
            .await
            .expect("agent_owner"),
        Some(member.user_id.clone())
    );
    assert_eq!(
        repository
            .owned_agents(&member.user_id, team)
            .await
            .expect("owned_agents"),
        vec![agent_id.clone()]
    );
    assert!(
        repository
            .owned_agents(&other_member.user_id, team)
            .await
            .expect("other owned_agents")
            .is_empty()
    );

    // Member sees and manages the agent's item; other_member does not.
    let member_managed = repository
        .page(
            &member,
            team,
            &PageQuery {
                managed_only: true,
                ..query("", 50, None)
            },
        )
        .await
        .expect("member managed");
    assert_eq!(names(&member_managed), ["Agent Secret"]);
    let member_search_managed = repository
        .page(
            &member,
            team,
            &PageQuery {
                managed_only: true,
                ..query("agent", 50, None)
            },
        )
        .await
        .expect("member search managed");
    assert_eq!(names(&member_search_managed), ["Agent Secret"]);
    let other_visible = repository
        .page(&other_member, team, &query("", 50, None))
        .await
        .expect("other visible");
    assert_eq!(names(&other_visible), ["Card"]);

    // Even if the member removes their explicit User grant, they still see it via owned agent.
    let mut no_user_grant = repository
        .get(team, agent_item.metadata.id)
        .await
        .expect("reload");
    no_user_grant.grants = vec![Grant {
        kind: GranteeKind::Agent,
        id: agent_id.to_string(),
        permission: Permission::Edit,
    }];
    repository
        .save(&no_user_grant, Some(no_user_grant.metadata.version))
        .await
        .expect("remove user grant");
    let member_list = repository.list(&member, team, "").await.expect("list");
    assert!(
        member_list
            .iter()
            .any(|item| item.metadata.id == agent_item.metadata.id)
    );
    let member_matched = repository
        .matching(&member, team, &["agent secret".into()])
        .await
        .expect("matching");
    assert_eq!(member_matched.len(), 1);
    assert!(
        repository
            .matching(&other_member, team, &["agent secret".into()])
            .await
            .expect("other matching")
            .is_empty()
    );
}
