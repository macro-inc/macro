use connector_core::model::{Account, AccountId, ConnectionConfig, ProviderId};
use macro_user_id::user_id::MacroUserIdStr;

use super::*;

fn user(email: &str) -> MacroUserId {
    MacroUserIdStr::try_from_email(email).unwrap()
}

fn row(user: &MacroUserId, id: &str, account: &str, version: u64) -> StoredConnection {
    StoredConnection {
        connection: Connection {
            id: ConnectionId(id.into()),
            user: user.clone(),
            provider: ProviderId("acme".into()),
            account: Account {
                id: AccountId(account.into()),
                label: account.into(),
            },
            scopes: Vec::new(),
            status: Status::Active,
        },
        config: ConnectionConfig::default(),
        sealed: Sealed(id.as_bytes().to_vec()),
        client: None,
        expires_at: None,
        issued_at: None,
        version,
    }
}

#[tokio::test]
async fn versions_start_fixed_and_count_credential_changes() {
    let repo = MemConnectionRepo::new();
    let alice = user("alice@example.com");
    let first = repo.upsert(row(&alice, "c1", "a", 42)).await.unwrap();
    assert_eq!(first.version, INITIAL_VERSION);
    let again = repo.upsert(row(&alice, "c2", "a", 0)).await.unwrap();
    assert_eq!(again.version, INITIAL_VERSION + 1);
    assert!(
        repo.swap_sealed(
            &alice,
            &first.connection.id,
            INITIAL_VERSION + 1,
            Sealed(vec![1]),
            None,
            None
        )
        .await
        .unwrap()
    );
    repo.set_status(&alice, &first.connection.id, Status::NeedsReauth)
        .await
        .unwrap();
    let now = repo.get(&alice, &first.connection.id).await.unwrap();
    assert_eq!(now.version, INITIAL_VERSION + 2);
}

#[tokio::test]
async fn rows_shows_every_users_rows() {
    let repo = MemConnectionRepo::new();
    let (alice, bob) = (user("alice@example.com"), user("bob@example.com"));
    repo.upsert(row(&alice, "c1", "a", 0)).await.unwrap();
    repo.upsert(row(&bob, "c2", "a", 0)).await.unwrap();
    let ids: Vec<String> = repo.rows().into_iter().map(|r| r.connection.id.0).collect();
    assert_eq!(ids, ["c1", "c2"]);
}

#[tokio::test]
async fn a_missing_or_foreign_row_is_not_found_to_every_write() {
    let repo = MemConnectionRepo::new();
    let (alice, bob) = (user("alice@example.com"), user("bob@example.com"));
    let id = repo
        .upsert(row(&alice, "c1", "a", 0))
        .await
        .unwrap()
        .connection
        .id;
    assert_eq!(
        repo.swap_sealed(&bob, &id, INITIAL_VERSION, Sealed(vec![]), None, None)
            .await,
        Err(Error::NotFound)
    );
    assert_eq!(
        repo.set_status(&bob, &id, Status::NeedsReauth).await,
        Err(Error::NotFound)
    );
    assert_eq!(repo.delete(&bob, &id).await, Err(Error::NotFound));
    assert_eq!(
        repo.delete(&alice, &ConnectionId("nowhere".into())).await,
        Err(Error::NotFound)
    );
}
