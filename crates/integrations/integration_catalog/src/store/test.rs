use super::*;
use integrations_core::catalog_admin::{CatalogAdmin, ChangeNote, MoveTarget};
use integrations_core::models::{ConnectStep, ConnectorKey};
use integrations_core::serving::SourceApp;
use integrations_core::source::{
    ApiTraits, ConnectRequest, ConnectionChange, Finish, Finished, Provider, Registered, Removal,
    RemoveMode, Source, SourceConnection, SourceInfo, SourceSet, UserId,
};
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use rootcause::report;
use std::collections::HashMap;

const SEED: &str = "migration:create_integration_catalog";
/// The later migration that narrows what serves to Connect, GitHub and
/// Composio's list.
const SERVE_ONLY: &str = "migration:catalog_serve_connect_native_composio";
/// The migration after it: Composio serves only Slack.
const SLACK_ONLY: &str = "migration:catalog_composio_serves_only_slack";
/// Then Composio serves Meta Ads too.
const META_ADS: &str = "migration:catalog_composio_serves_meta_ads";
/// Then Composio's Slack row names its `slackbot` toolkit.
const SLACKBOT: &str = "migration:catalog_composio_slack_is_slackbot";
/// Then Macro Connect's Microsoft stops serving.
const MICROSOFT_OFF: &str = "migration:catalog_macro_connect_microsoft_not_offered";
/// Then Pipedream is retired, its old spellings folded onto today's ids.
const RETIRE_PIPEDREAM: &str = "migration:catalog_retire_pipedream";

// The ids the seed's sources declare (each source crate's `ID`).
const NATIVE: SourceId = SourceId::new("native");
const CUSTOM: SourceId = SourceId::new("custom");
const MACRO_CONNECT: SourceId = SourceId::new("macro_connect");
const NANGO: SourceId = SourceId::new("nango");
const COMPOSIO: SourceId = SourceId::new("composio");
const PIPEDREAM: SourceId = SourceId::new("pipedream");
const ALL: [SourceId; 6] = [NATIVE, CUSTOM, MACRO_CONNECT, NANGO, COMPOSIO, PIPEDREAM];

fn app(slug: &str) -> ConnectorId {
    ConnectorId::parse(slug).unwrap()
}

fn source_app(id: &str) -> SourceAppId {
    SourceAppId::parse(id).unwrap()
}

fn store(pool: &PgPool) -> PgCatalogStore {
    PgCatalogStore::uncached(pool.clone(), ALL)
}

fn writer(pool: &PgPool) -> PgCatalogWriter {
    PgCatalogWriter::new(pool.clone(), ALL)
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_migrated_catalog_is_the_target_state(pool: PgPool) {
    // Reading checks the rules: no two serving rows of one integration, no
    // shared source app, every parent present.
    let table = PgCatalogStore::new(pool.clone(), ALL).read().await.unwrap();

    let statuses: BTreeMap<SourceId, ServingStatus> = table
        .sources()
        .map(|source| (source.source, source.status))
        .collect();
    assert_eq!(
        statuses,
        BTreeMap::from([
            (NATIVE, ServingStatus::Healthy),
            (CUSTOM, ServingStatus::Healthy),
            (MACRO_CONNECT, ServingStatus::Healthy),
            (NANGO, ServingStatus::Deprecating),
            (COMPOSIO, ServingStatus::Healthy),
            (PIPEDREAM, ServingStatus::Deprecated),
        ])
    );
    assert!(table.retired(PIPEDREAM));
    assert!(table.source_copy(PIPEDREAM).is_none());
    assert!(table.sources().all(|source| match source.source {
        COMPOSIO => source.status_set_by == SERVE_ONLY,
        PIPEDREAM => source.status_set_by == RETIRE_PIPEDREAM,
        _ => source.status_set_by == SEED,
    }));

    let mut counts: BTreeMap<(SourceId, ServingStatus), usize> = BTreeMap::new();
    for row in table.rows() {
        *counts.entry((row.source, row.status)).or_default() += 1;
        assert!(
            [
                SEED,
                SERVE_ONLY,
                SLACK_ONLY,
                META_ADS,
                SLACKBOT,
                MICROSOFT_OFF,
                RETIRE_PIPEDREAM
            ]
            .contains(&row.status_set_by.as_str()),
            "{}",
            row.status_set_by
        );
        assert!(row.endpoints.is_empty());
    }
    let count = |source, status| counts.get(&(source, status)).copied().unwrap_or(0);
    let overlays: i64 = sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM mcp_overlays"#)
        .fetch_one(&pool)
        .await
        .unwrap();

    // Native is GitHub and every vendor server of the built-in directory
    // (GitHub's among them); custom, servers added by URL, has no rows.
    assert_eq!(
        count(NATIVE, ServingStatus::Healthy) + count(NATIVE, ServingStatus::Deprecating),
        usize::try_from(overlays).unwrap()
    );
    assert!(table.rows().iter().all(|row| row.source != CUSTOM));
    assert!(count(PIPEDREAM, ServingStatus::Deprecated) > 1_500);
    assert_eq!(
        count(PIPEDREAM, ServingStatus::Deprecated),
        table
            .rows()
            .iter()
            .filter(|row| row.source == PIPEDREAM)
            .count()
    );
    assert!(count(MACRO_CONNECT, ServingStatus::Healthy) > 30);

    // GitHub is the native link's alone, and serves.
    let github = table.serving(&app("github")).unwrap();
    assert_eq!(github.source, NATIVE);

    // Macro Connect's Microsoft is not offered: neither it nor a product
    // serves.
    for integration in ["microsoft", "microsoft_onedrive", "microsoft_entra-id"] {
        assert!(table.serving(&app(integration)).is_none(), "{integration}");
    }

    // What serves: Connect's apps, GitHub on native, and Slack and Meta Ads
    // on Composio. No vendor server of the directory, no Nango or
    // Pipedream app.
    let serving: BTreeSet<(SourceId, &str)> = table
        .rows()
        .iter()
        .filter(|row| matches!(row.status, ServingStatus::Healthy | ServingStatus::Degraded))
        .filter(|row| row.source != MACRO_CONNECT)
        .map(|row| (row.source, row.integration.as_str()))
        .collect();
    assert_eq!(
        serving,
        BTreeSet::from([
            (NATIVE, "github"),
            (COMPOSIO, "meta_ads"),
            (COMPOSIO, "slack"),
        ])
    );

    // Every insert is in the history.
    let history: i64 = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integration_catalog_history WHERE set_by = $1"#,
        SEED
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    // The seed had one Composio row (Slack); the later migrations added
    // the rest of Composio's list and Meta Ads.
    let added = table
        .rows()
        .iter()
        .filter(|row| row.source == COMPOSIO)
        .count()
        - 1;
    assert_eq!(
        usize::try_from(history).unwrap(),
        table.rows().len() - added + ALL.len()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_app_the_repository_knows_has_its_row(pool: PgPool) {
    // The migration's literal lists were generated from these files
    // (integration_catalog/tooling/catalog_seed.py); an app added to them
    // since needs its row through the catalog write path.
    let table = store(&pool).read().await.unwrap();

    let snapshot: HashMap<String, serde_json::Value> = serde_json::from_str(include_str!(
        "../../../integrations/outbound/src/app_metadata/pipedream_apps.json"
    ))
    .unwrap();
    let mut missing: Vec<&str> = snapshot
        .keys()
        .filter(|slug| {
            table
                .row_of_source_app(PIPEDREAM, &source_app(slug))
                .is_none()
        })
        .map(String::as_str)
        .collect();
    missing.sort_unstable();
    assert!(
        missing.is_empty(),
        "Pipedream apps with no row: {missing:?}"
    );

    // `slack_v2` is Slack, at the slug Pipedream lists.
    let slack = table.row(&app("slack"), PIPEDREAM).unwrap();
    assert_eq!(slack.source_app.as_str(), "slack_v2");
    // An old spelling of an app served today is that app.
    for (slug, integration) in [
        ("confluence", "confluence-mcp"),
        ("microsoft_entra_id", "microsoft_entra-id"),
    ] {
        let row = table
            .row_of_source_app(PIPEDREAM, &source_app(slug))
            .unwrap();
        assert_eq!(row.integration.as_str(), integration);
    }

    let nango: BTreeMap<String, serde_json::Value> =
        serde_json::from_str(include_str!("../../../sources/source_nango/src/tools.json")).unwrap();
    for app_id in nango.keys() {
        assert!(
            table.row(&app(app_id), NANGO).is_some(),
            "{app_id} has no Nango row"
        );
    }

    // Vendor servers are the built-in directory, the native source's, under
    // their own slug; the custom source has no rows.
    let overlaid: BTreeSet<String> = sqlx::query_scalar!("SELECT app_slug FROM mcp_overlays")
        .fetch_all(&pool)
        .await
        .unwrap()
        .into_iter()
        .collect();
    for slug in overlaid.iter().filter(|slug| *slug != "github") {
        let row = table.row_of_source_app(NATIVE, &source_app(slug)).unwrap();
        assert_eq!(row.integration.as_str(), slug);
    }

    // Products are explicit rows on their provider's server, part of it.
    let drive = table.row(&app("google_drive"), MACRO_CONNECT).unwrap();
    assert_eq!(drive.source_app.as_str(), "google/drive");
    assert_eq!(drive.part_of, Some(app("google")));
    assert_eq!(table.serving(&app("google_drive")), Some(drive));
}

/// A source whose own catalog lists fixed apps; the write path asks it
/// nothing else.
struct Listing(SourceId, Vec<(&'static str, &'static [&'static str])>);

#[async_trait::async_trait]
impl Source<()> for Listing {
    fn info(&self) -> SourceInfo {
        SourceInfo {
            id: self.0,
            provider: Provider {
                key: "test",
                name: "Test",
                third_party: false,
            },
            api: ApiTraits::default(),
        }
    }

    async fn apps(&self) -> Result<Vec<SourceApp>, Report> {
        Ok(self
            .1
            .iter()
            .map(|(id, endpoints)| {
                SourceApp::new(
                    source_app(id),
                    endpoints
                        .iter()
                        .map(|name| EndpointName::parse(name).unwrap()),
                    integrations_core::serving::fixture::icon(id),
                )
                .named((*id == "acme_cloud").then(|| "Acme Cloud".to_owned()))
            })
            .collect())
    }

    async fn connections(&self, _user: &UserId) -> Result<Vec<SourceConnection<()>>, Report> {
        Err(report!("not used by the write path"))
    }

    async fn connect(&self, _request: ConnectRequest<'_>) -> Result<ConnectStep, Report> {
        Err(report!("not used by the write path"))
    }

    async fn finish(&self, _finish: Finish<'_>) -> Result<Option<Finished>, Report> {
        Err(report!("not used by the write path"))
    }

    async fn update(
        &self,
        _user: &UserId,
        _key: &ConnectorKey,
        _change: &ConnectionChange,
    ) -> Result<(), Report> {
        Err(report!("not used by the write path"))
    }

    async fn remove(
        &self,
        _user: &UserId,
        _key: &ConnectorKey,
        _mode: RemoveMode,
    ) -> Result<Removal, Report> {
        Err(report!("not used by the write path"))
    }
}

fn admin(pool: &PgPool) -> CatalogAdmin<(), PgCatalogStore> {
    let listing = |id, apps| Registered::new(Arc::new(Listing(id, apps)) as Arc<dyn Source<()>>);
    let sources = SourceSet::new(vec![
        listing(PIPEDREAM, vec![("linear", &["api", "mcp"])]),
        listing(NATIVE, vec![("linear", &["mcp"])]),
        listing(MACRO_CONNECT, vec![("linear", &["api", "mcp"])]),
        listing(
            NANGO,
            vec![("linear", &["api", "mcp"]), ("acme_cloud", &["mcp"])],
        ),
    ])
    .unwrap();
    CatalogAdmin::new(Arc::new(sources), Arc::new(writer(pool)), store(pool))
}

fn note(reason: &str) -> ChangeNote {
    ChangeNote {
        set_by: "operator@test".to_owned(),
        reason: reason.to_owned(),
    }
}

/// Connections reference `integration_apps`, so putting a row for an
/// integration the catalog names nowhere names it in the same change, from
/// its source's name, recorded once.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_new_integration_is_named_with_its_first_row(pool: PgPool) {
    let admin = admin(&pool);
    let acme = app("acme_cloud");
    let row = IntegrationRow::healthy(acme.clone(), NANGO, source_app("acme_cloud"));
    admin
        .put_rows(vec![row.clone()], &note("Acme on Nango"))
        .await
        .unwrap();
    admin
        .put_rows(
            vec![row.with_status(ServingStatus::Degraded)],
            &note("Acme degraded"),
        )
        .await
        .unwrap();

    let table = store(&pool).read().await.unwrap();
    let named = table.app(&acme).unwrap();
    assert_eq!(
        (named.name.as_str(), named.set_by.as_str()),
        ("Acme Cloud", "operator@test")
    );
    let recorded: Vec<String> = sqlx::query_scalar!(
        r#"SELECT reason FROM integration_catalog_history
           WHERE kind = 'app' AND integration_id = 'acme_cloud'"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(recorded, ["Acme on Nango"]);

    // A connection to it can be stored.
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id)
         VALUES ('019a0000-0000-7000-8000-0000000000ba', 'acme', 'acme@example.com', 'cus_acme')"
    )
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id)
           VALUES ('macro|acme@example.com', 'acme@example.com', '019a0000-0000-7000-8000-0000000000ba')"#
    )
    .execute(&pool)
    .await
    .unwrap();
    let keyed = sqlx::query_scalar!(
        "INSERT INTO nango_connections (user_id, app_slug, server_name, integration_key, connection_id)
         VALUES ('macro|acme@example.com', 'acme_cloud', 'Acme', 'acme_cloud', 'conn_1')
         RETURNING integration_id"
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(keyed.as_deref(), Some("acme_cloud"));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_move_is_one_change_with_its_history(pool: PgPool) {
    let admin = admin(&pool);
    let linear = app("linear");
    let before = store(&pool).read().await.unwrap();
    let connect = before.row(&linear, MACRO_CONNECT).unwrap().clone();
    assert_eq!(connect.status, ServingStatus::Healthy);

    admin
        .move_integration(
            &linear,
            MoveTarget {
                source: NANGO,
                source_app: source_app("linear"),
                part_of: None,
                endpoints: BTreeMap::new(),
                user_copy: Some("Reconnect Linear to keep it working.".to_owned()),
            },
            &note("Linear moves"),
        )
        .await
        .unwrap();

    let after = store(&pool).read().await.unwrap();
    let moved_from = after.row(&linear, MACRO_CONNECT).unwrap();
    assert_eq!(moved_from.status, ServingStatus::Deprecating);
    assert_eq!(moved_from.status_set_by, "operator@test");
    assert!(moved_from.status_since > connect.status_since);
    assert_eq!(
        moved_from.user_copy.as_deref(),
        Some("Reconnect Linear to keep it working.")
    );
    assert_eq!(
        after.row(&linear, NANGO).unwrap().status,
        ServingStatus::Healthy
    );
    // The vendor server's row was not serving and stays as it was.
    assert_eq!(after.row(&linear, NATIVE), before.row(&linear, NATIVE));

    let history = sqlx::query!(
        r#"SELECT source AS "source!", before IS NULL AS "inserted!", after->>'status' AS status, reason
           FROM integration_catalog_history
           WHERE integration_id = 'linear' AND set_by = 'operator@test'
           ORDER BY id"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let history: Vec<(String, bool, Option<String>, String)> = history
        .into_iter()
        .map(|row| (row.source, row.inserted, row.status, row.reason))
        .collect();
    assert_eq!(
        history,
        vec![
            (
                "macro_connect".to_owned(),
                false,
                Some("deprecating".to_owned()),
                "Linear moves".to_owned()
            ),
            (
                "nango".to_owned(),
                true,
                Some("healthy".to_owned()),
                "Linear moves".to_owned()
            ),
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_index_refuses_a_second_serving_row(pool: PgPool) {
    // Bypassing the write path's checks, the database still refuses a
    // second serving row beside Connect's.
    let error = writer(&pool)
        .write(
            rows_change(vec![IntegrationRow::healthy(
                app("linear"),
                NANGO,
                source_app("linear"),
            )]),
            None,
            "operator@test",
            "two serving rows",
        )
        .await;
    assert!(error.is_err());

    // Nothing of the change stays.
    let rows: i64 = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integration_sources WHERE source = 'nango' AND integration_id = 'linear'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let history: i64 = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integration_catalog_history WHERE set_by = 'operator@test'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!((rows, history), (0, 0));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_product_and_its_parent_are_written_in_one_change(pool: PgPool) {
    // The parent is inserted in the same change as the row part of it: the
    // database checks `part_of` at commit.
    writer(&pool)
        .write(
            rows_change(vec![
                IntegrationRow::healthy(app("acme_drive"), NANGO, source_app("acme/drive"))
                    .with_status(ServingStatus::Deprecating)
                    .part_of(app("acme")),
                IntegrationRow::healthy(app("acme"), NANGO, source_app("acme"))
                    .with_status(ServingStatus::Deprecating),
            ]),
            None,
            "operator@test",
            "a product",
        )
        .await
        .unwrap();

    let table = store(&pool).read().await.unwrap();
    assert_eq!(
        table.row(&app("acme_drive"), NANGO).unwrap().part_of,
        Some(app("acme"))
    );

    // A parent with no row on the source is refused, whole.
    let refused = writer(&pool)
        .write(
            rows_change(vec![
                IntegrationRow::healthy(app("other_drive"), NANGO, source_app("other/drive"))
                    .with_status(ServingStatus::Deprecating)
                    .part_of(app("other")),
            ]),
            None,
            "operator@test",
            "an orphan",
        )
        .await;
    assert!(refused.is_err());
    assert!(
        store(&pool)
            .read()
            .await
            .unwrap()
            .row(&app("other_drive"), NANGO)
            .is_none()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_source_outage_is_one_row_with_its_history(pool: PgPool) {
    let admin = admin(&pool);
    admin
        .set_source(
            NANGO,
            ServingStatus::Degraded,
            Some("Some apps are having trouble.".to_owned()),
            &note("vendor outage"),
        )
        .await
        .unwrap();
    // Copy alone changes; the status's time stays.
    admin
        .set_source(
            NANGO,
            ServingStatus::Degraded,
            Some("Some apps are still having trouble.".to_owned()),
            &note("update"),
        )
        .await
        .unwrap();

    let table = store(&pool).read().await.unwrap();
    assert_eq!(table.source_status(NANGO), ServingStatus::Degraded);
    assert_eq!(
        table.source_copy(NANGO),
        Some("Some apps are still having trouble.")
    );

    let history = sqlx::query!(
        r#"SELECT before->>'status' AS before_status, after->>'status' AS after_status,
                  (before->>'status_since') = (after->>'status_since') AS "same_since"
           FROM integration_catalog_history
           WHERE kind = 'source' AND source = 'nango' AND set_by = 'operator@test'
           ORDER BY id"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(history.len(), 2);
    assert_eq!(history[0].before_status.as_deref(), Some("deprecating"));
    assert_eq!(history[0].after_status.as_deref(), Some("degraded"));
    assert_eq!(history[1].same_since, Some(true));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_read_is_reused_for_a_minute(pool: PgPool) {
    let cached = PgCatalogStore::new(pool.clone(), ALL);
    let first = cached.read().await.unwrap();

    writer(&pool)
        .write(
            CatalogChange::SourceStatus {
                source: NANGO,
                status: ServingStatus::Degraded,
                user_copy: None,
            },
            None,
            "operator@test",
            "cache",
        )
        .await
        .unwrap();

    let second = cached.read().await.unwrap();
    assert!(Arc::ptr_eq(&first, &second));
    let fresh = store(&pool).read().await.unwrap();
    assert_eq!(fresh.source_status(NANGO), ServingStatus::Degraded);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_source_this_process_does_not_register_is_left_out_of_the_read(pool: PgPool) {
    // A process without Composio's key: the seed still names it.
    let without_composio = [NATIVE, CUSTOM, MACRO_CONNECT, NANGO, PIPEDREAM];

    let table = PgCatalogStore::new(pool.clone(), without_composio)
        .read()
        .await
        .unwrap();

    assert!(table.sources().all(|source| source.source != COMPOSIO));
    assert!(table.rows().iter().all(|row| row.source != COMPOSIO));
    // Every other source keeps its rows.
    let full = store(&pool).read().await.unwrap();
    assert_eq!(
        table.rows().len(),
        full.rows()
            .iter()
            .filter(|row| row.source != COMPOSIO)
            .count()
    );
    assert!(full.rows().iter().any(|row| row.source == COMPOSIO));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_process_with_only_the_always_built_sources_reads_the_seed(pool: PgPool) {
    // A stack without Doppler: no connector, Nango or Composio.
    let table = PgCatalogStore::new(pool, [NATIVE, CUSTOM, PIPEDREAM])
        .read()
        .await
        .unwrap();

    let sources: BTreeSet<SourceId> = table.sources().map(|source| source.source).collect();
    assert_eq!(sources, BTreeSet::from([NATIVE, CUSTOM, PIPEDREAM]));
    assert!(
        table
            .rows()
            .iter()
            .all(|row| [NATIVE, CUSTOM, PIPEDREAM].contains(&row.source))
    );
    assert!(table.rows().iter().any(|row| row.source == NATIVE));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_change_checked_against_stale_tables_is_refused(pool: PgPool) {
    let checked = store(&pool).read().await.unwrap();
    let writer = writer(&pool);
    // Another change lands after the check.
    writer
        .write(
            CatalogChange::SourceStatus {
                source: NANGO,
                status: ServingStatus::Degraded,
                user_copy: None,
            },
            None,
            "operator@test",
            "first",
        )
        .await
        .unwrap();
    let degraded = |table: &CatalogTable| {
        table
            .row(&app("linear"), MACRO_CONNECT)
            .cloned()
            .unwrap()
            .with_status(ServingStatus::Degraded)
    };

    let refused = writer
        .write(
            rows_change(vec![degraded(&checked)]),
            Some(&checked),
            "operator@test",
            "second",
        )
        .await
        .unwrap_err();
    assert!(
        refused
            .downcast_current_context::<CatalogChanged>()
            .is_some()
    );
    let history: i64 = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integration_catalog_history WHERE reason = 'second'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(history, 0);

    // Checked again against the tables as they stand, it is written.
    let current = store(&pool).read().await.unwrap();
    writer
        .write(
            rows_change(vec![degraded(&current)]),
            Some(&current),
            "operator@test",
            "second",
        )
        .await
        .unwrap();
}

/// `catalog_split_integration_apps`: every integration a user connects is
/// named once, Connect's products are not, and each name is in the history.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn every_integration_but_a_product_has_its_name(pool: PgPool) {
    let table = store(&pool).read().await.unwrap();

    let google = table.app(&app("google")).unwrap();
    assert_eq!(google.name, "Google Drive, Docs & Sheets");
    for product in ["Drive", "Docs", "Sheets"] {
        assert!(google.description.as_deref().unwrap().contains(product));
    }
    let microsoft = table.app(&app("microsoft")).unwrap();
    for product in [
        "OneDrive",
        "Excel",
        "OneNote",
        "SharePoint",
        "Bookings",
        "Entra ID",
    ] {
        assert!(
            microsoft.description.as_deref().unwrap().contains(product),
            "{product}"
        );
    }
    assert_eq!(table.app(&app("slack")).unwrap().name, "Slack");
    assert_eq!(table.app(&app("github")).unwrap().name, "GitHub");

    let unnamed: Vec<&ConnectorId> = table
        .integrations()
        .filter(|integration| {
            (table.part_of(integration).is_none()) == table.app(integration).is_none()
        })
        .collect();
    assert!(
        unnamed.is_empty(),
        "products named, or integrations unnamed: {unnamed:?}"
    );
    for product in [
        "google_docs",
        "google_drive",
        "google_sheets",
        "microsoft_bookings",
        "microsoft_entra-id",
        "microsoft_excel",
        "microsoft_onedrive",
        "microsoft_onenote",
        "microsoft_sharepoint",
    ] {
        assert!(table.app(&app(product)).is_none(), "{product}");
    }

    let recorded: i64 = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integration_catalog_history AS history
           JOIN integration_apps AS named ON named.id = history.integration_id
           WHERE history.kind = 'app' AND history.source IS NULL
             AND history.after = to_jsonb(named) - 'search'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(usize::try_from(recorded).unwrap(), table.apps().count());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_app_is_written_with_its_history_and_found_by_its_words(pool: PgPool) {
    let before = store(&pool).read().await.unwrap();
    let mut linear = before.app(&app("linear")).unwrap().clone();
    linear.name = "Linear Issues".to_owned();
    linear.description = Some("Issue tracking for product teams.".to_owned());
    linear.icon = Some(Icon::parse("https://linear.app/icon.png").unwrap());
    writer(&pool)
        .write(
            CatalogChange::App(linear),
            Some(&before),
            "operator@test",
            "rename",
        )
        .await
        .unwrap();

    let after = store(&pool).read().await.unwrap();
    let written = after.app(&app("linear")).unwrap();
    assert_eq!(written.name, "Linear Issues");
    assert_eq!(
        written.icon.as_ref().map(Icon::as_str),
        Some("https://linear.app/icon.png")
    );
    assert_eq!(written.set_by, "operator@test");
    // Every other part of the catalog is as it was.
    assert_eq!(after.rows(), before.rows());

    let history = sqlx::query!(
        r#"SELECT before->>'name' AS before_name, after->>'name' AS after_name,
                  after ? 'search' AS "has_search!"
           FROM integration_catalog_history
           WHERE kind = 'app' AND integration_id = 'linear' AND set_by = 'operator@test'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(history.before_name.as_deref(), Some("Linear"));
    assert_eq!(history.after_name.as_deref(), Some("Linear Issues"));
    assert!(!history.has_search);

    // The search vector follows the row.
    let found = sqlx::query_scalar!(
        r#"SELECT id FROM integration_apps
           WHERE search @@ plainto_tsquery('simple', 'tracking product')"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(found.contains(&"linear".to_owned()), "{found:?}");

    // A change checked against the tables before this one is refused.
    let refused = writer(&pool)
        .write(
            CatalogChange::App(IntegrationApp::named(app("linear"), "Stale")),
            Some(&before),
            "operator@test",
            "stale",
        )
        .await
        .unwrap_err();
    assert!(
        refused
            .downcast_current_context::<CatalogChanged>()
            .is_some()
    );
}

/// A change putting `rows` and naming no new integration.
fn rows_change(rows: Vec<IntegrationRow>) -> CatalogChange {
    CatalogChange::Rows {
        rows,
        new_apps: Vec::new(),
    }
}
