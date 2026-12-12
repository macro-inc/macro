use super::*;
use crate::test_support::fakes::{FakeAvailability, FakeProvider};
use async_trait::async_trait;
use passwords_core::{
    ports::{Provisioned, SetupError, VaultSetup},
    service::PasswordService,
};
use std::sync::atomic::{AtomicUsize, Ordering};

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn setup_rows_record_states_backoff_and_count_as_team_data(pool: PgPool) {
    let (team, _) = another_team(&pool).await;
    let repository = PgRepository::new(pool).expect("repository");
    assert!(!repository.has_team_data(team).await.expect("team data"));
    assert_eq!(repository.vault_setup(team).await.expect("state"), None);

    assert!(repository.request_vault_setup(team).await.expect("request"));
    assert!(!repository.request_vault_setup(team).await.expect("repeat"));
    assert_eq!(
        repository.vault_setup(team).await.expect("state"),
        Some(VaultSetupState::SettingUp)
    );
    // A namespace may exist from here on, so team deletion must purge it.
    assert!(repository.has_team_data(team).await.expect("team data"));
    assert!(!repository.has_vault_values(team).await.expect("values"));
    assert_eq!(
        repository
            .vault_setup_due()
            .await
            .expect("due")
            .into_iter()
            .map(|setup| setup.team)
            .collect::<Vec<_>>(),
        vec![team]
    );

    // A failed attempt backs off: not due again right away.
    repository
        .record_vault_setup(team, VaultSetupState::SettingUp)
        .await
        .expect("retry");
    let (attempts, delay) = sqlx::query!(
        r#"SELECT attempts, (next_attempt_at - now()) > interval '4 seconds' AS "delayed!" FROM password_vault_setup WHERE team_id=$1"#,
        team.0
    )
    .fetch_one(&repository.pool)
    .await
    .map(|row| (row.attempts, row.delayed))
    .expect("row");
    assert_eq!((attempts, delay), (1, true));
    assert!(repository.vault_setup_due().await.expect("due").is_empty());

    sqlx::query!(
        "UPDATE password_vault_setup SET next_attempt_at=now() - interval '1 second' WHERE team_id=$1",
        team.0
    )
    .execute(&repository.pool)
    .await
    .expect("make due");
    assert_eq!(
        repository
            .vault_setup_due()
            .await
            .expect("due")
            .into_iter()
            .map(|setup| setup.team)
            .collect::<Vec<_>>(),
        vec![team]
    );

    // A closed team is never due, and a late outcome neither reopens nor
    // recreates its request.
    repository.close_team(team).await.expect("close");
    assert!(repository.vault_setup_due().await.expect("due").is_empty());
    assert!(!repository.team_purged(team).await.expect("purged"));
    repository.purge_team_metadata(team).await.expect("purge");
    assert!(
        repository.team_purged(team).await.expect("purged"),
        "a retried team deletion finds the purge finished"
    );
    for state in [
        VaultSetupState::Ready,
        VaultSetupState::Failed,
        VaultSetupState::NeedsRecovery,
    ] {
        repository
            .record_vault_setup(team, state)
            .await
            .expect("late outcome");
        assert_eq!(repository.vault_setup(team).await.expect("state"), None);
    }
    assert!(
        !repository.request_vault_setup(team).await.expect("request"),
        "a closed team never gets a new setup request"
    );
    assert_eq!(repository.vault_setup(team).await.expect("state"), None);

    // Deleting the team removes its request.
    let open = owned_team(&repository.pool, "open").await;
    assert!(repository.request_vault_setup(open).await.expect("request"));
    sqlx::query!("DELETE FROM team WHERE id=$1", open.0)
        .execute(&repository.pool)
        .await
        .expect("delete team");
    assert_eq!(repository.vault_setup(open).await.expect("state"), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn drift_is_recorded_without_a_request_and_outcomes_only_finish_open_requests(pool: PgPool) {
    let (team, _) = another_team(&pool).await;
    let repository = PgRepository::new(pool).expect("repository");
    repository
        .record_vault_setup(team, VaultSetupState::NeedsRecovery)
        .await
        .expect("drift");
    assert_eq!(
        repository.vault_setup(team).await.expect("state"),
        Some(VaultSetupState::NeedsRecovery)
    );
    // Neither a late retry nor a late success reopens it.
    for state in [VaultSetupState::SettingUp, VaultSetupState::Ready] {
        repository
            .record_vault_setup(team, state)
            .await
            .expect("late");
        assert_eq!(
            repository.vault_setup(team).await.expect("state"),
            Some(VaultSetupState::NeedsRecovery)
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_items_intents_and_enrollments_prove_a_namespace_existed(pool: PgPool) {
    let (team, actor) = another_team(&pool).await;
    let (repository, _, mut record) = folder_fixture(pool).await;
    assert!(
        repository
            .has_vault_values(record.metadata.team_id)
            .await
            .expect("values")
    );
    record.metadata.team_id = team;
    record.metadata.id = ItemId(Uuid::now_v7());
    record.user_id = actor.user_id.clone();
    // Folders need no namespace, so they are no proof one existed.
    repository
        .save_folder(&Folder {
            id: Uuid::now_v7(),
            team_id: team,
            name: "Operations".into(),
            parent_id: None,
        })
        .await
        .expect("folder");
    assert!(!repository.has_vault_values(team).await.expect("values"));
    repository
        .stage(Uuid::now_v7(), &record, &actor.user_id)
        .await
        .expect("intent");
    assert!(repository.has_vault_values(team).await.expect("values"));
}

/// A provisioner that holds every call until the gate opens, and counts calls.
struct GatedSetup {
    calls: AtomicUsize,
    entered: tokio::sync::Notify,
    gate: tokio::sync::Semaphore,
    outcome: Result<Provisioned, SetupError>,
    provider: Arc<FakeProvider>,
}
#[async_trait]
impl VaultSetup for GatedSetup {
    fn configured(&self) -> bool {
        true
    }
    async fn provision(
        &self,
        _team: TeamId,
        _deadline: std::time::Duration,
    ) -> Result<Provisioned, SetupError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        self.entered.notify_one();
        let _permit = self.gate.acquire().await.expect("gate");
        if self.outcome.is_ok() {
            self.provider.unprovisioned.store(false, Ordering::SeqCst);
        }
        self.outcome
    }
    async fn namespace_exists(&self, _team: TeamId) -> Result<bool, SetupError> {
        Ok(false)
    }
}

fn login(operation_id: Uuid) -> WriteItem {
    WriteItem {
        private: false,
        operation_id,
        name: "Work login".into(),
        kind: ItemKind::Login,
        url: None,
        folder_id: None,
        favorite: false,
        expected_version: None,
        values: SecretValues {
            username: SecretString("login".into()),
            password: SecretString("sensitive-test-marker".into()),
            notes: SecretString(String::new()),
            fields: vec![],
        },
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn concurrent_first_writes_ask_the_provisioner_once(pool: PgPool) {
    // A member's team with no items yet: its first write sets the vault up.
    let (team, actor) = another_team(&pool).await;
    let repository = PgRepository::new(pool).expect("repository");
    let repository = Arc::new(repository);
    let provider = Arc::new(FakeProvider::new());
    provider.unprovisioned.store(true, Ordering::SeqCst);
    let setup = Arc::new(GatedSetup {
        calls: AtomicUsize::new(0),
        entered: tokio::sync::Notify::new(),
        gate: tokio::sync::Semaphore::new(0),
        outcome: Ok(Provisioned { created: true }),
        provider: provider.clone(),
    });
    let service = Arc::new(PasswordService {
        repository: repository.clone(),
        provider: provider.clone(),
        availability: Arc::new(FakeAvailability),
        setup: setup.clone(),
        changes: Arc::new(passwords_core::ports::NoVaultChanges),
    });
    let first = tokio::spawn({
        let (service, actor) = (service.clone(), actor.clone());
        async move { service.create(&actor, team, login(Uuid::now_v7())).await }
    });
    setup.entered.notified().await;
    // While the first write holds the lease, every other first write is turned
    // away; none reaches the provisioner.
    let others = futures::future::join_all(
        (0..7).map(|_| service.create(&actor, team, login(Uuid::now_v7()))),
    )
    .await;
    assert!(
        others
            .iter()
            .all(|result| result.as_ref().err() == Some(&Error::Busy))
    );
    setup.gate.add_permits(8);
    first
        .await
        .expect("task")
        .expect("first write saves once the vault is set up");
    assert_eq!(setup.calls.load(Ordering::SeqCst), 1);
    assert_eq!(
        repository.vault_setup(team).await.expect("state"),
        Some(VaultSetupState::Ready)
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_timed_out_first_write_releases_the_lease_before_it_returns(pool: PgPool) {
    // A member's team with no items yet: its first write sets the vault up.
    let (team, actor) = another_team(&pool).await;
    let repository = PgRepository::new(pool).expect("repository");
    let repository = Arc::new(repository);
    let provider = Arc::new(FakeProvider::new());
    provider.unprovisioned.store(true, Ordering::SeqCst);
    let setup = Arc::new(GatedSetup {
        calls: AtomicUsize::new(0),
        entered: tokio::sync::Notify::new(),
        gate: tokio::sync::Semaphore::new(1),
        outcome: Err(SetupError::Unavailable),
        provider: provider.clone(),
    });
    let service = PasswordService {
        repository: repository.clone(),
        provider,
        availability: Arc::new(FakeAvailability),
        setup,
        changes: Arc::new(passwords_core::ports::NoVaultChanges),
    };
    assert_eq!(
        service
            .create(&actor, team, login(Uuid::now_v7()))
            .await
            .err(),
        Some(Error::SettingUp)
    );
    // No pool draining: the lease was rolled back before the error returned.
    let _lease = repository
        .lock(team, ItemId(Uuid::now_v7()))
        .await
        .expect("the lease is free at once");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_resume_worker_gets_the_trace_of_the_write_that_requested_setup(pool: PgPool) {
    use opentelemetry::trace::{TraceContextExt, TracerProvider};
    use tracing::Instrument;
    use tracing_opentelemetry::OpenTelemetrySpanExt;
    use tracing_subscriber::layer::SubscriberExt;
    let (team, _) = another_team(&pool).await;
    let repository = PgRepository::new(pool).expect("repository");
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let _subscriber = tracing::subscriber::set_default(
        tracing_subscriber::registry()
            .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("vault-setup-test"))),
    );
    let write = tracing::info_span!("passwords.create");
    let requested = write.context().span().span_context().trace_id().to_string();
    assert!(
        repository
            .request_vault_setup(team)
            .instrument(write)
            .await
            .expect("request")
    );
    let due = repository.vault_setup_due().await.expect("due");
    assert_eq!(
        due,
        vec![DueVaultSetup {
            team,
            requested_trace_id: Some(requested),
        }]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_backfill_requests_setup_once_for_each_live_team_without_one(pool: PgPool) {
    let fresh = owned_team(&pool, "fresh").await;
    let closed = owned_team(&pool, "closed").await;
    let asked = owned_team(&pool, "asked").await;
    let repository = PgRepository::new(pool).expect("repository");
    repository.close_team(closed).await.expect("close");
    assert!(
        repository
            .request_vault_setup(asked)
            .await
            .expect("request")
    );
    repository
        .record_vault_setup(asked, VaultSetupState::Ready)
        .await
        .expect("ready");

    assert!(
        repository
            .request_missing_vault_setups(100)
            .await
            .expect("backfill")
            >= 1
    );
    assert_eq!(
        repository.vault_setup(fresh).await.expect("state"),
        Some(VaultSetupState::SettingUp)
    );
    assert_eq!(repository.vault_setup(closed).await.expect("state"), None);
    assert_eq!(
        repository.vault_setup(asked).await.expect("state"),
        Some(VaultSetupState::Ready)
    );
    // Every team without a setup has one now: a second pass requests nothing.
    assert_eq!(
        repository
            .request_missing_vault_setups(100)
            .await
            .expect("backfill"),
        0
    );
}

/// A team with its own owner, named so several can exist in one test.
async fn owned_team(pool: &PgPool, name: &str) -> TeamId {
    let team = TeamId(Uuid::now_v7());
    let account = Uuid::now_v7();
    let email = format!("{name}-owner@example.test");
    let user_id = format!("macro|{email}");
    sqlx::query!(
        "INSERT INTO macro_user(id,username,email,stripe_customer_id) VALUES($1,$2,$2,$3)",
        account,
        email,
        format!("fixture-{account}")
    )
    .execute(pool)
    .await
    .expect("account");
    sqlx::query!(
        r#"INSERT INTO "User"(id,email,macro_user_id) VALUES($1,$2,$3)"#,
        user_id,
        email,
        account
    )
    .execute(pool)
    .await
    .expect("user");
    sqlx::query!(
        "INSERT INTO team(id,name,owner_id) VALUES($1,$2,$3)",
        team.0,
        name,
        user_id
    )
    .execute(pool)
    .await
    .expect("team");
    team
}
