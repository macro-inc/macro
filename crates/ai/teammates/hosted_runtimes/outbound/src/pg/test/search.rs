//! The computers an operator's `list` finds.

use hosted_runtimes_core::computer_admin::{ComputerQuery, ComputerSearches};

use super::*;

fn query(limit: u8) -> ComputerQuery {
    ComputerQuery {
        host: None,
        team: None,
        agent: None,
        hibernated: None,
        limit,
    }
}

fn id(n: u128) -> ComputerId {
    ComputerId::new_from_uuid(Uuid::from_u128(n))
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_list_is_newest_first_and_narrowed_by_each_filter(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    let host = host(&repo, "search-1", 31, 7, 3).await;
    for n in 1..=3 {
        bought(&repo, n).await;
    }
    // The first is oldest, the third is hibernated and runs an agent.
    sqlx::query!(
        "UPDATE hosted_runtime SET created_at = created_at - interval '1 hour' WHERE id = $1",
        id(1).as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        "UPDATE hosted_runtime SET hibernated_at = $2, agent_user_id = 'macro|owner@example.com' WHERE id = $1",
        id(3).as_uuid(),
        now(),
    )
    .execute(&pool)
    .await
    .unwrap();

    assert_eq!(
        repo.search(&query(100)).await.unwrap(),
        [id(3), id(2), id(1)]
    );
    assert_eq!(repo.search(&query(2)).await.unwrap(), [id(3), id(2)]);
    assert_eq!(
        repo.search(&ComputerQuery {
            team: Some(TEAM),
            host: Some(host.id),
            ..query(100)
        })
        .await
        .unwrap(),
        [id(3), id(2), id(1)]
    );
    assert_eq!(
        repo.search(&ComputerQuery {
            hibernated: Some(false),
            ..query(100)
        })
        .await
        .unwrap(),
        [id(2), id(1)]
    );
    assert_eq!(
        repo.search(&ComputerQuery {
            agent: Some(MacroUserIdStr::try_from("macro|owner@example.com".to_owned()).unwrap()),
            ..query(100)
        })
        .await
        .unwrap(),
        [id(3)]
    );
    assert!(
        repo.search(&ComputerQuery {
            team: Some(Uuid::from_u128(0xbeef)),
            ..query(100)
        })
        .await
        .unwrap()
        .is_empty()
    );
}
