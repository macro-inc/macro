use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use chrono::{DateTime, Utc};
use document_storage_rpc::{ErrorCode, ErrorResponse, StarterGuide};
use macro_user_id::user_id::MacroUserIdStr;
use reqwest::StatusCode;

use super::*;

#[derive(Clone)]
struct FakeDssCleanup {
    vault_calls: Arc<AtomicUsize>,
    vault_result: Arc<Mutex<Result<(), ErrorCode>>>,
}

impl FakeDssCleanup {
    fn failing(code: ErrorCode) -> Self {
        Self {
            vault_calls: Arc::new(AtomicUsize::new(0)),
            vault_result: Arc::new(Mutex::new(Err(code))),
        }
    }

    fn set_vault_result(&self, result: Result<(), ErrorCode>) {
        *self.vault_result.lock().unwrap() = result;
    }

    fn vault_calls(&self) -> usize {
        self.vault_calls.load(Ordering::SeqCst)
    }
}

impl Cleanup for FakeDssCleanup {
    type Error = ErrorResponse;

    async fn delete_user_items(&self, _user: &MacroUserIdStr<'_>) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn purge_owned_entity(&self, _request: OwnedEntityPurge) -> Result<(), Self::Error> {
        Ok(())
    }

    async fn delete_team_passwords(&self, _team_id: Uuid) -> Result<(), Self::Error> {
        self.vault_calls.fetch_add(1, Ordering::SeqCst);
        match *self.vault_result.lock().unwrap() {
            Ok(()) => Ok(()),
            Err(code) => Err(ErrorResponse::new(code, "test vault error")),
        }
    }

    async fn initialize_starter_docs(
        &self,
        _acting_user: &MacroUserIdStr<'_>,
        _id_seed: Uuid,
    ) -> Result<Option<StarterGuide>, Self::Error> {
        Ok(None)
    }
}

/// A team with no computers to release.
struct NoComputers;

#[async_trait::async_trait]
impl crate::domain::team_computers::TeamComputers for NoComputers {
    async fn release_team(&self, _team_id: Uuid) -> Result<(), rootcause::Report> {
        Ok(())
    }
}

fn record(owner: Owner) -> EntityRecord {
    EntityRecord {
        id: Uuid::from_u128(0xc4a7),
        entity_type: RegisteredEntityType::Chat,
        owner,
        created_at: DateTime::<Utc>::UNIX_EPOCH,
        updated_at: DateTime::<Utc>::UNIX_EPOCH,
        deleted_at: Some(DateTime::<Utc>::UNIX_EPOCH),
    }
}

#[test]
fn only_no_content_counts_as_purged() {
    assert_eq!(route_purge_outcome(StatusCode::NO_CONTENT), Ok(()));
    assert_eq!(
        route_purge_outcome(StatusCode::CONFLICT),
        Err(RoutePurgeError::OwnedElsewhere)
    );
    assert_eq!(
        route_purge_outcome(StatusCode::NOT_FOUND),
        Err(RoutePurgeError::UnexpectedResponse { status: 404 })
    );
    assert_eq!(
        route_purge_outcome(StatusCode::OK),
        Err(RoutePurgeError::UnexpectedResponse { status: 200 })
    );
    assert_eq!(
        route_purge_outcome(StatusCode::INTERNAL_SERVER_ERROR),
        Err(RoutePurgeError::UnexpectedResponse { status: 500 })
    );
}

#[test]
fn registry_rows_of_teams_and_bots_become_purgeable_and_a_users_row_is_refused() {
    let bot = BotId::new_from_uuid(Uuid::from_u128(0xb07));
    let team = Uuid::from_u128(0x7ea);

    assert_eq!(
        owned_entity_ref(record(Owner::Bot(bot))).unwrap(),
        OwnedEntityRef {
            id: Uuid::from_u128(0xc4a7),
            entity_type: RegisteredEntityType::Chat,
            owner: TeamDeletionOwner::Bot(bot),
        }
    );
    assert_eq!(
        owned_entity_ref(record(Owner::Team(team))).unwrap(),
        OwnedEntityRef {
            id: Uuid::from_u128(0xc4a7),
            entity_type: RegisteredEntityType::Chat,
            owner: TeamDeletionOwner::Team(team),
        }
    );
    let user = MacroUserIdStr::parse_from_str("macro|member@example.com").unwrap();
    assert!(owned_entity_ref(record(Owner::User(user))).is_err());
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn empty_team_skips_disabled_vault_rpc_but_existing_state_requires_acknowledged_purge(
    pool: sqlx::PgPool,
) {
    use {passwords_core::models::TeamId, passwords_core::ports::Repository};
    let repository =
        Arc::new(passwords_outbound::postgres::PgRepository::new(pool.clone()).unwrap());
    let team = Uuid::now_v7();
    let dss = Arc::new(FakeDssCleanup::failing(ErrorCode::VaultUnavailable));
    let adapter = TeamOwnedEntityCleanupAdapter::new(
        repository.clone(),
        bots_outbound::pg_bots_repo::PgBotsRepo::new(pool.clone()),
        entity_registry_core::EntityRegistryServiceImpl::new(
            entity_registry_outbound::pg_entity_registry_repo::PgEntityRegistryRepository::new(
                pool.clone(),
            ),
        ),
        dss.clone(),
        TeamOwnedEntityCleanupConfig {
            internal_key: "internal-key".into(),
            harness_url: "http://127.0.0.1:1".into(),
            scheduled_action_url: "http://127.0.0.1:1".into(),
        },
        Arc::new(NoComputers),
    )
    .unwrap();
    // A disabled/unconfigured DSS must never be consulted for a proven empty team.
    adapter.prepare_team_deletion(team).await.unwrap();
    assert_eq!(dss.vault_calls(), 0);
    assert!(!repository.has_team_data(TeamId(team)).await.unwrap());

    // Even a retained namespace tombstone is existing state, never "empty".
    repository.close_team(TeamId(team)).await.unwrap();
    for (expected_calls, outcome) in [
        (1, Err(ErrorCode::Internal)),
        (2, Err(ErrorCode::VaultUnavailable)),
        (3, Err(ErrorCode::VaultBusy)),
        (4, Ok(())),
    ] {
        dss.set_vault_result(outcome);
        let result = adapter.prepare_team_deletion(team).await;
        assert_eq!(result.is_ok(), outcome.is_ok());
        assert_eq!(dss.vault_calls(), expected_calls);
        assert!(repository.has_team_data(TeamId(team)).await.unwrap());
    }
}

#[sqlx::test(migrator = "macro_db_migrator::MACRO_DB_MIGRATIONS")]
async fn empty_deletion_proof_keeps_first_create_lease_admission_closed_until_deletion_finishes(
    pool: sqlx::PgPool,
) {
    use teams_core::owned_entity_cleanup::clear_team;
    use {
        passwords_core::models::Error, passwords_core::models::ItemId,
        passwords_core::models::TeamId, passwords_core::ports::Repository,
    };
    let repository =
        Arc::new(passwords_outbound::postgres::PgRepository::new(pool.clone()).unwrap());
    let dss = Arc::new(FakeDssCleanup::failing(ErrorCode::VaultUnavailable));
    let adapter = TeamOwnedEntityCleanupAdapter::new(
        repository.clone(),
        bots_outbound::pg_bots_repo::PgBotsRepo::new(pool.clone()),
        entity_registry_core::EntityRegistryServiceImpl::new(
            entity_registry_outbound::pg_entity_registry_repo::PgEntityRegistryRepository::new(
                pool.clone(),
            ),
        ),
        dss.clone(),
        TeamOwnedEntityCleanupConfig {
            internal_key: "internal-key".into(),
            harness_url: "http://127.0.0.1:1".into(),
            scheduled_action_url: "http://127.0.0.1:1".into(),
        },
        Arc::new(NoComputers),
    )
    .unwrap();
    let team = TeamId(Uuid::now_v7());
    let cleared = clear_team(&adapter, team.0).await.unwrap();
    assert_eq!(dss.vault_calls(), 0);
    assert!(
        !repository.has_team_data(team).await.unwrap(),
        "empty deletion creates no fence or journal"
    );
    let create_repository = repository.clone();
    let create_admission =
        tokio::spawn(async move { create_repository.lock(team, ItemId(Uuid::now_v7())).await });
    assert!(matches!(create_admission.await.unwrap(), Err(Error::Busy)));
    assert_eq!(cleared.team_id(), team.0);
    // The proof is borrowed by the actual team-row deletion; it must retain its
    // guard after clear_team has returned, throughout subscription and row work.
    drop(cleared);
    // SQLx queues transaction rollback on Drop. Complete it deterministically.
    let mut connections = Vec::new();
    for _ in 0..pool.options().get_max_connections() {
        connections.push(pool.acquire().await.unwrap());
    }
    drop(connections);
    let admission = repository.lock(team, ItemId(Uuid::now_v7())).await.unwrap();
    drop(admission);
}
