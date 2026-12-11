//! An Attio import end to end against the real ledger and an in-memory CRM,
//! read by the real `import_attio` REST client through the connectors fake
//! from the labelled Attio REST stand-in (synthetic records in Attio's
//! documented shapes, not Attio).

use std::time::Duration;

use import_attio_outbound::client::AttioApi;
use import_attio_outbound::standin::AttioStandin;
use {integration_catalog::fake::FakeConnection, integration_catalog::fake::FakeConnectors};

use super::hubspot::{Crm, crm_for};
use super::*;
use import_core::models::{CrmLoss, CrmLossCount, NotionImportReport};
use import_core::ports::DealOutcome;
use import_core::service::WorkspaceImporter;

/// Every import's rollout, on or off for everyone.
struct Rollout(bool);

#[async_trait::async_trait]
impl import_core::ports::ImportRollout for Rollout {
    async fn enabled_for(&self, _user: &MacroUserIdStr<'static>, _source: ImportSource) -> bool {
        self.0
    }
}

/// The stand-in workspace's id and URL slug.
const WORKSPACE: &str = "5d5d5d5d-0000-4000-8000-000000000001";
const SLUG: &str = "standin-synthetic";

fn attio_service(
    pool: &PgPool,
    owner: &MacroUserIdStr<'static>,
    standin: AttioStandin,
    crm: Arc<Crm>,
    tracker: TaskTracker,
) -> Service {
    let connectors = FakeConnectors::new()
        .with_catalog_app("attio")
        .with_connection(
            owner,
            FakeConnection::app("attio").answering_with(move |call| {
                standin.respond(&call.method, &call.url, call.body.as_ref())
            }),
        )
        .build();
    service(pool, Writer::default(), CancellationToken::new(), tracker)
        .with_attio(Arc::new(AttioApi::new(Arc::new(connectors))))
        .with_import_rollout(Arc::new(Rollout(true)))
        .with_crm_writer(crm)
}

/// A review for `owner`'s Attio plan, as the agent presents it.
async fn present(pool: &PgPool, service: &Service, owner: &MacroUserIdStr<'static>) -> Uuid {
    let session = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session (id, owner_id, bot_id, harness, model, workspace, for_warming) VALUES ($1, $2, '00000000-0000-0000-0000-00000000a2a2', 'macro-inmem', 'test-model', '/workspace', false)"#,
        session,
        owner.as_ref(),
    )
    .execute(pool)
    .await
    .unwrap();
    let review = Uuid::now_v7();
    sqlx::query!(
        r#"INSERT INTO agent_session_review (id, agent_session_id, record) VALUES ($1, $2, '{}'::jsonb)"#,
        review,
        session,
    )
    .execute(pool)
    .await
    .unwrap();
    service
        .attach_workspace_review(
            owner,
            ImportSource::Attio,
            review,
            AgentSessionId::new_from_uuid(session),
        )
        .await
        .unwrap();
    review
}

/// Plan, present, approve and finish writing one Attio import.
async fn import(
    pool: &PgPool,
    standin: AttioStandin,
    crm: Arc<Crm>,
    owner: &MacroUserIdStr<'static>,
) -> NotionImportReport {
    let tracker = TaskTracker::new();
    let service = attio_service(pool, owner, standin, crm, tracker.clone());
    let planned = service
        .prepare_workspace_import(owner, ImportSource::Attio, None, Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(pool, &service, owner).await;
    match service
        .start_workspace_write(
            owner,
            ImportSource::Attio,
            review,
            NotionWriteChoices::default(),
        )
        .await
    {
        Ok(_) => {}
        // A re-run whose plan holds nothing new.
        Err(ImportError::NotReady(_)) => {}
        Err(error) => panic!("{error:?}"),
    }
    tracker.close();
    tracker.wait().await;
    service
        .workspace_import_report(owner, ImportSource::Attio)
        .await
        .unwrap()
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn imports_the_stand_in_workspace_into_the_crm_and_reruns_add_nothing(pool: PgPool) {
    let team = Uuid::now_v7();
    // The stand-in's first member is standin-owner@example.com.
    let owner = teammate(&pool, "standin-owner", team).await;
    let crm = crm_for(team, &[&owner]);
    let standin = AttioStandin::new;

    let report = import(&pool, standin(), crm.clone(), &owner).await;

    // Attio's live deal stages become one pipeline, in order.
    let pipelines = crm.pipelines.lock().unwrap().clone();
    assert_eq!(pipelines.len(), 1);
    assert_eq!(pipelines[0].1, "Attio deals");
    assert_eq!(pipelines[0].2, ["Lead", "In Progress", "Won", "Lost"]);

    // Every company, keyed by its first domain.
    let companies = crm.companies.lock().unwrap().clone();
    assert_eq!(companies.len(), 5, "{companies:?}");
    let (anvils, _, _) = companies
        .iter()
        .find(|(_, _, domain)| domain.as_deref() == Some("anvils.standin.test"))
        .unwrap()
        .clone();
    assert!(
        companies
            .iter()
            .any(|(_, name, domain)| name == "nameless.standin.test"
                && domain.as_deref() == Some("nameless.standin.test"))
    );

    // People become contacts with every address, under their company.
    let contacts = crm.contacts.lock().unwrap().clone();
    assert_eq!(contacts.len(), 3);
    let ada = contacts
        .iter()
        .find(|(_, contact)| contact.name == "Ada Standin")
        .unwrap()
        .1
        .clone();
    assert_eq!(ada.emails, ["ada@anvils.standin.test"]);
    assert_eq!(ada.company, Some(anvils));

    // The stage titled Won is won; the deal with no company is not written.
    let entries = crm.entries.lock().unwrap().clone();
    assert_eq!(entries.len(), 2, "{entries:?}");
    let won = entries
        .iter()
        .find(|(_, _, entry)| entry.name == "Anvil order (synthetic)")
        .unwrap()
        .2
        .clone();
    assert_eq!(won.company, anvils);
    assert_eq!(won.stage.as_deref(), Some("Won"));
    assert_eq!(won.outcome, DealOutcome::Won);
    assert_eq!(won.amount, Some(4200.0));
    assert_eq!(won.currency.as_deref(), Some("USD"));
    // Its owner is a workspace member outside the team: left unassigned.
    assert_eq!(won.owner, None);
    let pilot = entries
        .iter()
        .find(|(_, _, entry)| entry.name == "Rocket pilot (synthetic)")
        .unwrap()
        .2
        .clone();
    assert_eq!(pilot.outcome, DealOutcome::Open);
    assert_eq!(pilot.stage.as_deref(), Some("In Progress"));
    // The owner is stored as the matched member's Macro user id.
    assert_eq!(pilot.owner.as_deref(), Some(owner.as_ref()));
    assert!(
        won.link
            .starts_with(&format!("https://app.attio.com/{SLUG}/deal/")),
        "{}",
        won.link
    );

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(report.failures.is_empty(), "{:?}", report.failures);
    assert!(report.hubspot.is_none());
    let attio = report.attio.unwrap();
    assert_eq!(
        (
            attio.pipelines,
            attio.companies,
            attio.contacts,
            attio.deals
        ),
        (1, 5, 3, 3)
    );
    for loss in [
        CrmLoss::DealWithoutCompany,
        CrmLoss::OwnerNotMember,
        CrmLoss::AdditionalDomains,
    ] {
        assert!(
            attio.losses.contains(&CrmLossCount { loss, count: 1 }),
            "{loss:?} in {:?}",
            attio.losses
        );
    }
    assert_eq!((attio.owners, attio.owners_matched), (2, 1));
    assert!(
        attio
            .custom_properties
            .contains(&"companies.standin_tier".to_owned()),
        "{:?}",
        attio.custom_properties
    );
    // Every ledger row is keyed by the workspace.
    let rows = PgImportRepo::new(pool.clone())
        .list(&owner, Some(ImportSource::Attio), None)
        .await
        .unwrap();
    assert!(
        rows.iter()
            .all(|row| row.foreign_id.starts_with(&format!("{WORKSPACE}:"))),
        "{:?}",
        rows.iter().map(|row| &row.foreign_id).collect::<Vec<_>>()
    );

    // A second run of the same workspace creates nothing.
    import(&pool, standin(), crm.clone(), &owner).await;
    assert_eq!(crm.pipelines.lock().unwrap().len(), 1);
    assert_eq!(crm.companies.lock().unwrap().len(), 5);
    assert_eq!(crm.contacts.lock().unwrap().len(), 3);
    assert_eq!(crm.entries.lock().unwrap().len(), 2);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_deals_companies_and_people_still_import(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "standin-owner", team).await;
    let crm = crm_for(team, &[&owner]);

    let report = import(
        &pool,
        AttioStandin::new().without_deals(),
        crm.clone(),
        &owner,
    )
    .await;

    assert_eq!(report.status, Some(RunStatus::Completed), "{report:?}");
    assert!(crm.pipelines.lock().unwrap().is_empty());
    assert!(crm.entries.lock().unwrap().is_empty());
    assert_eq!(crm.companies.lock().unwrap().len(), 5);
    assert_eq!(crm.contacts.lock().unwrap().len(), 3);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn without_an_attio_connection_the_user_is_asked_to_connect(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "standin-owner", team).await;
    let crm = crm_for(team, &[&owner]);
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_attio(Arc::new(AttioApi::new(Arc::new(
        FakeConnectors::new().with_catalog_app("attio").build(),
    ))))
    .with_import_rollout(Arc::new(Rollout(true)))
    .with_crm_writer(crm);

    let error = service
        .prepare_workspace_import(&owner, ImportSource::Attio, None, Duration::from_secs(5))
        .await
        .unwrap_err();

    assert!(
        matches!(
            error,
            ImportError::Attio(import_attio_core::AttioError::NotConnected)
        ),
        "{error:?}"
    );
    assert!(
        service
            .workspace_import_report(&owner, ImportSource::Attio)
            .await
            .unwrap()
            .status
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn with_the_rollout_off_a_plan_is_refused_before_reading_attio(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "standin-owner", team).await;
    let crm = crm_for(team, &[&owner]);
    let fake = FakeConnectors::new()
        .with_catalog_app("attio")
        .with_connection(&owner, FakeConnection::app("attio"));
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_attio(Arc::new(AttioApi::new(Arc::new(fake.build()))))
    .with_import_rollout(Arc::new(Rollout(false)))
    .with_crm_writer(crm);

    let error = service
        .prepare_workspace_import(&owner, ImportSource::Attio, None, Duration::from_secs(5))
        .await
        .unwrap_err();

    assert!(
        matches!(error, ImportError::NotRolledOut(ImportSource::Attio)),
        "{error:?}"
    );
    assert!(fake.api_calls().is_empty());
    assert!(
        service
            .workspace_import_report(&owner, ImportSource::Attio)
            .await
            .unwrap()
            .status
            .is_none()
    );
}

/// An Attio run planned while the flag was on, adopted after it went off:
/// planning refuses before a single Attio request.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_adopted_run_after_the_flag_went_off_makes_no_attio_request(pool: PgPool) {
    use import_core::service::workspace::Importer;

    let team = Uuid::now_v7();
    let owner = teammate(&pool, "standin-owner", team).await;
    let fake = FakeConnectors::new()
        .with_catalog_app("attio")
        .with_connection(&owner, FakeConnection::app("attio"));
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_attio(Arc::new(AttioApi::new(Arc::new(fake.build()))))
    .with_import_rollout(Arc::new(Rollout(false)))
    .with_crm_writer(crm_for(team, &[&owner]))
    .scoped(ImportSource::Attio);

    let error = service
        .plan(
            &owner,
            import_notion_core::model::ImportScope::Everything,
            NotionSharing::Team,
            &JobControl::new(
                CancellationToken::new(),
                import_core::ports::RunLease {
                    owner: Uuid::nil(),
                    epoch: 0,
                    review: None,
                    attempt: uuid::Uuid::nil(),
                },
            ),
        )
        .await
        .unwrap_err();

    assert!(
        matches!(error, ImportError::NotRolledOut(ImportSource::Attio)),
        "{error:?}"
    );
    assert!(fake.api_calls().is_empty());
}

/// The real reader, but the user switches Attio to another account once the
/// read has finished and passed its own check: in the window where planning
/// looks up teammates' copies before staging.
struct SwitchesAfterReading {
    reader: AttioApi<integrations_core::mcp_runtime::Connectors>,
    accounts: integration_catalog::fake::FakeAccounts,
    owner: MacroUserIdStr<'static>,
}

#[async_trait::async_trait]
impl import_attio_core::AttioConnections for SwitchesAfterReading {
    async fn connected(
        &self,
        user: &MacroUserIdStr<'static>,
    ) -> std::result::Result<bool, import_attio_core::AttioError> {
        self.reader.connected(user).await
    }

    async fn read(
        &self,
        user: &MacroUserIdStr<'static>,
        job: &str,
        progress: &(dyn Fn(import_attio_core::ReadProgress) + Send + Sync),
    ) -> std::result::Result<import_attio_core::Read, import_attio_core::AttioError> {
        let read = self.reader.read(user, job, progress).await?;
        self.accounts.switch(&self.owner, "attio", "second");
        Ok(read)
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_account_switch_after_the_read_never_reaches_review(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "standin-owner", team).await;
    let crm = crm_for(team, &[&owner]);
    let standin = AttioStandin::new();
    let fake = FakeConnectors::new()
        .with_catalog_app("attio")
        .with_connection(
            &owner,
            FakeConnection::app("attio")
                .with_account("first")
                .answering_with(move |call| {
                    standin.respond(&call.method, &call.url, call.body.as_ref())
                }),
        );
    let reader = SwitchesAfterReading {
        reader: AttioApi::new(Arc::new(fake.build())),
        accounts: fake.accounts(),
        owner: owner.clone(),
    };
    let tracker = TaskTracker::new();
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        tracker.clone(),
    )
    .with_attio(Arc::new(reader))
    .with_import_rollout(Arc::new(Rollout(true)))
    .with_crm_writer(crm);

    let _ = service
        .prepare_workspace_import(&owner, ImportSource::Attio, None, Duration::from_secs(60))
        .await;
    tracker.close();
    tracker.wait().await;
    let report = service
        .workspace_import_report(&owner, ImportSource::Attio)
        .await
        .unwrap();

    assert_eq!(report.status, Some(RunStatus::Failed), "{report:?}");
    assert_eq!(
        report.error_kind,
        Some(RunErrorKind::Interrupted),
        "{report:?}"
    );
    assert!(report.attio.is_none(), "{report:?}");
    assert_eq!(
        sqlx::query_scalar!(
            "SELECT count(*) FROM import_entity WHERE user_id = $1",
            owner.as_ref()
        )
        .fetch_one(&pool)
        .await
        .unwrap(),
        Some(0)
    );
}

/// Whose copy of a stand-in company the ledger already holds, so planning
/// awaits a lifecycle read of it: a teammate's (read while looking up team
/// copies) or the owner's own (read while preparing to replace the plan).
#[derive(Clone, Copy, Debug)]
enum HeldCopy {
    Teammate,
    Owner,
}

/// The user switches Attio to another account while planning awaits the
/// lifecycle read of `held`'s copy, after Attio was read and checked.
async fn switch_while_reading_a_held_copy(pool: PgPool, held: HeldCopy) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "standin-owner", team).await;
    let other = teammate(&pool, "standin-teammate", team).await;
    let (holder, team_id) = match held {
        HeldCopy::Teammate => (&other, Some(team)),
        HeldCopy::Owner => (&owner, None),
    };
    let held_id = Uuid::now_v7();
    sqlx::query!(
        "INSERT INTO import_entity (id, user_id, team_id, source, foreign_id, status, initiator, kind, entity_id, entity_type)
         VALUES ($1, $2, $3, 'attio', $4, 'imported', 'chat', 'attio_company', $5, 'md')",
        held_id,
        holder.as_ref(),
        team_id,
        format!("{WORKSPACE}:companies:5c0c0000-0000-4000-8000-000000000001"),
        Uuid::now_v7().to_string(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let standin = AttioStandin::new();
    let fake = FakeConnectors::new()
        .with_catalog_app("attio")
        .with_connection(
            &owner,
            FakeConnection::app("attio")
                .with_account("first")
                .answering_with(move |call| {
                    standin.respond(&call.method, &call.url, call.body.as_ref())
                }),
        );
    let accounts = fake.accounts();
    let switching = owner.clone();
    let writer = Writer {
        on_target_read: Some(Arc::new(move || {
            accounts.switch(&switching, "attio", "second");
        })),
        ..Writer::default()
    };
    let tracker = TaskTracker::new();
    let service = service(&pool, writer, CancellationToken::new(), tracker.clone())
        .with_attio(Arc::new(AttioApi::new(Arc::new(fake.build()))))
        .with_import_rollout(Arc::new(Rollout(true)))
        .with_crm_writer(crm_for(team, &[&owner, &other]));

    let _ = service
        .prepare_workspace_import(&owner, ImportSource::Attio, None, Duration::from_secs(60))
        .await;
    tracker.close();
    tracker.wait().await;
    let report = service
        .workspace_import_report(&owner, ImportSource::Attio)
        .await
        .unwrap();

    assert_eq!(
        report.status,
        Some(RunStatus::Failed),
        "{held:?} {report:?}"
    );
    assert_eq!(
        report.error_kind,
        Some(RunErrorKind::Interrupted),
        "{held:?} {report:?}"
    );
    let staged: Vec<Uuid> = sqlx::query_scalar!(
        "SELECT id FROM import_entity WHERE user_id = $1 AND source = 'attio'",
        owner.as_ref()
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let held_only: Vec<Uuid> = match held {
        HeldCopy::Teammate => Vec::new(),
        HeldCopy::Owner => vec![held_id],
    };
    assert_eq!(staged, held_only, "{held:?}: nothing new staged");
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_account_switch_during_the_team_copy_lookup_stages_nothing(pool: PgPool) {
    switch_while_reading_a_held_copy(pool, HeldCopy::Teammate).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_account_switch_during_the_owners_ledger_lookup_stages_nothing(pool: PgPool) {
    switch_while_reading_a_held_copy(pool, HeldCopy::Owner).await;
}

/// The rollout flag is a write kill switch: with it off, approving a ready
/// Attio plan writes nothing, and neither does a write resumed, adopted or
/// newly scheduled, which all enter the shared CRM writer.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_attio_write_waits_on_its_rollout(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "standin-owner", team).await;
    let crm = crm_for(team, &[&owner]);
    let on = attio_service(
        &pool,
        &owner,
        AttioStandin::new(),
        crm.clone(),
        TaskTracker::new(),
    );
    let planned = on
        .prepare_workspace_import(&owner, ImportSource::Attio, None, Duration::from_secs(60))
        .await
        .unwrap();
    assert_eq!(planned.status, Some(RunStatus::Ready), "{planned:?}");
    let review = present(&pool, &on, &owner).await;
    let off = attio_service(
        &pool,
        &owner,
        AttioStandin::new(),
        crm.clone(),
        TaskTracker::new(),
    )
    .with_import_rollout(Arc::new(Rollout(false)));

    let approved = off
        .start_workspace_write(
            &owner,
            ImportSource::Attio,
            review,
            NotionWriteChoices::default(),
        )
        .await;
    assert!(
        matches!(
            approved,
            Err(ImportError::NotRolledOut(ImportSource::Attio))
        ),
        "{approved:?}"
    );
    let resumed = off
        .scoped(ImportSource::Attio)
        .write_attio(
            &owner,
            review,
            &JobControl::new(
                CancellationToken::new(),
                import_core::ports::RunLease {
                    owner: Uuid::nil(),
                    epoch: 0,
                    review: None,
                    attempt: uuid::Uuid::nil(),
                },
            ),
        )
        .await;
    assert!(
        matches!(resumed, Err(ImportError::NotRolledOut(ImportSource::Attio))),
        "{resumed:?}"
    );
    assert!(crm.pipelines.lock().unwrap().is_empty());
    assert!(crm.companies.lock().unwrap().is_empty());
    assert!(crm.contacts.lock().unwrap().is_empty());
    assert!(crm.entries.lock().unwrap().is_empty());
    let runs = PgImportRepo::new(pool.clone())
        .list_runs(&owner)
        .await
        .unwrap();
    assert_eq!(
        runs[0].status,
        RunStatus::Ready,
        "the plan is left as it was"
    );
}
