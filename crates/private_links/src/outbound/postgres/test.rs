use super::PgPrivateLinkRepository;
use crate::domain::{
    models::{AppPath, NewPrivateLink, PrivateLinkTarget, PrivateLinkToken},
    ports::PrivateLinkRepository,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use macro_user_id::user_id::MacroUserIdStr;
use model_entity::EntityType;
use sqlx::PgPool;
use std::str::FromStr;

const DOCUMENT_ID: &str = "0190f5a4-0000-7000-8000-000000000001";

fn link(path: &str) -> NewPrivateLink {
    NewPrivateLink {
        token: PrivateLinkToken::generate(),
        target: PrivateLinkTarget {
            entity_type: EntityType::Document,
            entity_id: DOCUMENT_ID.to_owned(),
            path: AppPath::parse(path, DOCUMENT_ID).expect("path"),
        },
        created_by: MacroUserIdStr::try_from("macro|owner@test.example".to_owned())
            .expect("user"),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stored_link_is_found_by_its_token(pool: PgPool) {
    let repo = PgPrivateLinkRepository::new(pool);
    let new = link("/md/0190f5a4-0000-7000-8000-000000000001");

    let token = repo.insert(&new).await.expect("stored");
    let found = repo.find(&new.token).await.expect("read");

    assert_eq!(token, Some(new.token.clone()));
    assert_eq!(found, Some(new.target));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_same_target_keeps_its_first_token(pool: PgPool) {
    let repo = PgPrivateLinkRepository::new(pool);
    let first = link("/md/0190f5a4-0000-7000-8000-000000000001");
    let again = link("/md/0190f5a4-0000-7000-8000-000000000001");
    let other_path = link("/task/0190f5a4-0000-7000-8000-000000000001");

    repo.insert(&first).await.expect("stored");
    let again_insert = repo.insert(&again).await.expect("no conflict error");
    repo.insert(&other_path).await.expect("stored");

    assert_eq!(again_insert, None);
    assert_eq!(
        repo.find_token(&again.target).await.expect("read"),
        Some(first.token)
    );
    assert_eq!(
        repo.count_for_item(EntityType::Document, DOCUMENT_ID)
            .await
            .expect("count"),
        2
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_unknown_token_finds_nothing(pool: PgPool) {
    let repo = PgPrivateLinkRepository::new(pool);
    let token = PrivateLinkToken::from_str("AAAAAAAAAAAAAAAAAAAAAA").expect("token");

    assert_eq!(repo.find(&token).await.expect("read"), None);
}
