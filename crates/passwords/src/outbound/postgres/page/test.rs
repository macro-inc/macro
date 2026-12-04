use super::*;
use crate::outbound::postgres::test::folder_fixture;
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
}
