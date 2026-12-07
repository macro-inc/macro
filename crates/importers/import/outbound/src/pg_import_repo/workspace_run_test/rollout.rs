//! A CRM source whose rollout leaves the user out: refused before a run
//! starts, and an adopted run reads nothing. HubSpot stands in for any
//! flagged source, through a rollout that turns it off.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use import_hubspot_core::{HubspotConnections, HubspotError, Inventory, ReadProgress};

use super::hubspot::crm_for;
use super::*;
use import_core::ports::{ImportError, ImportRollout};
use import_core::service::WorkspaceImporter;
use import_core::service::workspace::Importer;

/// A rollout that leaves out one source.
struct Without(ImportSource);

#[async_trait]
impl ImportRollout for Without {
    async fn enabled_for(&self, _: &MacroUserIdStr<'static>, source: ImportSource) -> bool {
        source != self.0
    }
}

/// A connected HubSpot that counts every read and reads nothing.
#[derive(Default)]
struct Counting {
    reads: AtomicUsize,
}

#[async_trait]
impl HubspotConnections for Counting {
    async fn connected(
        &self,
        _: &MacroUserIdStr<'static>,
    ) -> std::result::Result<bool, HubspotError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(true)
    }
    async fn inventory(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &(dyn Fn(ReadProgress) + Send + Sync),
    ) -> std::result::Result<Inventory, HubspotError> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Err(HubspotError::Unavailable)
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_source_the_rollout_leaves_out_is_refused_and_an_adopted_run_reads_nothing(pool: PgPool) {
    let team = Uuid::now_v7();
    let owner = teammate(&pool, "rollout-owner", team).await;
    let reader = Arc::new(Counting::default());
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_hubspot(reader.clone())
    .with_crm_writer(crm_for(team, &[&owner]))
    .with_import_rollout(Arc::new(Without(ImportSource::Hubspot)))
    .scoped(ImportSource::Hubspot);

    let refused = service
        .prepare_workspace_import(&owner, ImportSource::Hubspot, None, Duration::from_secs(5))
        .await
        .unwrap_err();
    // A run planned before the rollout went off, adopted now.
    let adopted = service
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
        matches!(refused, ImportError::NotRolledOut(ImportSource::Hubspot)),
        "{refused:?}"
    );
    assert!(
        matches!(adopted, ImportError::NotRolledOut(ImportSource::Hubspot)),
        "{adopted:?}"
    );
    assert_eq!(reader.reads.load(Ordering::SeqCst), 0);
    assert_eq!(
        refused.to_string(),
        "the HubSpot import is not turned on for this account yet"
    );
}

/// A connected tracker that counts every read and reads nothing.
#[derive(Default)]
struct CountingTracker {
    reads: AtomicUsize,
}

#[async_trait]
impl import_tracker_core::model::TrackerConnections for CountingTracker {
    async fn inventory(
        &self,
        _: &MacroUserIdStr<'static>,
        _: &(dyn Fn(usize, usize) + Send + Sync),
    ) -> std::result::Result<
        import_tracker_core::model::Inventory,
        import_tracker_core::model::TrackerError,
    > {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(import_tracker_core::model::Inventory::default())
    }
}

/// Asana waits on its rollout flag: with it off, planning is refused before a
/// run starts and an adopted run reads nothing, while Linear and Jira, which
/// wait on no flag, still plan.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn asana_waits_on_its_rollout_and_other_trackers_do_not(pool: PgPool) {
    let owner = user("asana-rollout-owner");
    let asana = Arc::new(CountingTracker::default());
    let linear = Arc::new(CountingTracker::default());
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_tracker_connections(
        linear.clone(),
        Arc::new(CountingTracker::default()),
        asana.clone(),
    )
    .with_import_rollout(Arc::new(import_core::ports::ImportsOff));

    let refused = service
        .prepare_workspace_import(&owner, ImportSource::Asana, None, Duration::from_secs(5))
        .await
        .unwrap_err();
    let adopted = service
        .scoped(ImportSource::Asana)
        .plan(
            &owner,
            import_notion_core::model::ImportScope::Everything,
            NotionSharing::Personal,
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
    service
        .scoped(ImportSource::Linear)
        .plan(
            &owner,
            import_notion_core::model::ImportScope::Everything,
            NotionSharing::Personal,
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
        .unwrap();

    assert!(
        matches!(refused, ImportError::NotRolledOut(ImportSource::Asana)),
        "{refused:?}"
    );
    assert!(
        matches!(adopted, ImportError::NotRolledOut(ImportSource::Asana)),
        "{adopted:?}"
    );
    assert_eq!(asana.reads.load(Ordering::SeqCst), 0);
    assert_eq!(linear.reads.load(Ordering::SeqCst), 1);
    assert_eq!(
        ImportSource::Asana.rollout_flag(),
        Some("enable-asana-import")
    );
}

/// A source whose app the connector catalog lists for MCP only is not
/// available, even to a user who connected it: refused before a run starts,
/// an adopted run reads nothing, and the tool tells the agent not to ask
/// for a connection.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_source_without_an_api_in_the_catalog_is_not_available(pool: PgPool) {
    use connectors_outbound::fake::{FakeConnection, FakeConnectors};

    let team = Uuid::now_v7();
    let owner = teammate(&pool, "unavailable-owner", team).await;
    let connectors = FakeConnectors::new()
        .with_service_app("hubspot", false)
        .with_connection(&owner, FakeConnection::app("hubspot"))
        .build();
    let reader = Arc::new(Counting::default());
    let service = service(
        &pool,
        Writer::default(),
        CancellationToken::new(),
        TaskTracker::new(),
    )
    .with_hubspot(reader.clone())
    .with_crm_writer(crm_for(team, &[&owner]))
    .with_import_rollout(Arc::new(Without(ImportSource::Asana)))
    .with_source_api_access(Arc::new(crate::source_api_access::ConnectorsApiAccess(
        Arc::new(connectors),
    )))
    .scoped(ImportSource::Hubspot);

    let refused = service
        .prepare_workspace_import(&owner, ImportSource::Hubspot, None, Duration::from_secs(5))
        .await
        .unwrap_err();
    let adopted = service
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

    for error in [&refused, &adopted] {
        assert!(
            matches!(error, ImportError::SourceUnavailable(ImportSource::Hubspot)),
            "{error:?}"
        );
    }
    assert_eq!(reader.reads.load(Ordering::SeqCst), 0);
    assert_eq!(
        refused.to_string(),
        "importing from HubSpot is not available"
    );
}
