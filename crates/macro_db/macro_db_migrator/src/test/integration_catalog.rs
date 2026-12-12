//! The migration creating the connector catalog: on a fresh database and over
//! production-shaped connections it seeds the target state (one table for
//! everyone, at most one serving row per integration, Connect serving what it
//! serves in prod, every Pipedream row deprecated), every connection keeps a
//! row through its own source, agents pinned to a re-keyed Connect id follow
//! it, the seed takes no lock beyond reads on existing tables but the agent
//! pins it rewrites, and it is quick. Then the later migrations changing what
//! serves, each with its down migration, and the split of the catalog into
//! integration_sources and integration_apps, which code from before it still
//! reads and writes through the view `integrations`. Then the connection
//! stores keyed by integration, which code from before it still writes,
//! Macro Connect's Microsoft no longer offered, and the catalog without
//! products.
//!
//! The tests of the migrations before the split query `integrations` while it
//! is still the table; the checked macros see today's schema, where it is a
//! view whose columns all read as nullable, hence the `!` overrides.

use super::{EMPTY_PUBLIC_SCHEMA, MACRO_DB_MIGRATIONS};
use sqlx::{PgPool, migrate::Migrator};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};

const INTEGRATION_CATALOG: i64 = 20261210231201;
/// `catalog_serve_connect_native_composio`, which narrows what the seed
/// serves; the seed's tests run the migrations before it.
const SERVE_ONLY: i64 = 20261211173401;
/// `catalog_composio_serves_only_slack`, which then narrows Composio to Slack.
const SLACK_ONLY: i64 = 20261211175234;
/// `catalog_composio_serves_meta_ads`, which has Composio serve Meta Ads.
const META_ADS: i64 = 20261211190139;
/// `catalog_composio_slack_is_slackbot`, which moves Composio's Slack row to
/// its `slackbot` toolkit.
const SLACKBOT: i64 = 20261211193951;
/// `catalog_split_integration_apps`, which renames `integrations` to
/// `integration_sources` behind a view of the old name and adds
/// `integration_apps`.
const SPLIT: i64 = 20261211225537;
/// `connection_stores_keyed_by_integration`, which gives every connection
/// store an `integration_id` referencing `integration_apps`.
const CONNECTION_KEYS: i64 = 20261211233119;
/// `catalog_macro_connect_microsoft_not_offered`, which stops Macro
/// Connect's Microsoft and its products.
const MICROSOFT_OFF: i64 = 20261211235428;
/// `catalog_drop_products`, which deletes the products' rows, re-keys their
/// connections to their integrations and makes every key NOT NULL.
const DROP_PRODUCTS: i64 = 20261212003338;
const MIGRATION: &str = include_str!(
    "../../../macro_db_client/migrations/20261210231201_create_integration_catalog.sql"
);
/// Connect's providers enabled in prod at the registry revision the seed was
/// generated from, written by the generator beside the migration
/// (`integration_catalog/tooling/catalog_seed.py --fixture`).
const CONNECT_PROD: &str = include_str!("integration_catalog_connect_prod.txt");

fn migrator_before(version: i64) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version < version)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    }
}

/// The migrations up to and including `version`, with their down migrations.
fn migrator_through(version: i64) -> Migrator {
    Migrator {
        migrations: Cow::Owned(
            MACRO_DB_MIGRATIONS
                .iter()
                .filter(|migration| migration.version <= version)
                .cloned()
                .collect(),
        ),
        ..Migrator::DEFAULT
    }
}

async fn before_the_catalog(pool: &PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(pool)
        .await
        .unwrap();
    migrator_before(INTEGRATION_CATALOG)
        .run(pool)
        .await
        .unwrap();
    sqlx::raw_sql(include_str!("integration_catalog_before.sql"))
        .execute(pool)
        .await
        .unwrap();
}

/// The rules the seed holds to whatever the database held before.
async fn assert_target_state(pool: &PgPool) {
    let sources = sqlx::query!(
        r#"SELECT id, status::text AS "status!", user_copy, status_set_by FROM sources ORDER BY id"#
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let statuses: Vec<(&str, &str)> = sources
        .iter()
        .map(|source| (source.id.as_str(), source.status.as_str()))
        .collect();
    assert_eq!(
        statuses,
        vec![
            ("composio", "deprecating"),
            ("custom", "healthy"),
            ("macro_connect", "healthy"),
            ("nango", "deprecating"),
            ("native", "healthy"),
            ("pipedream", "degraded"),
        ]
    );
    for source in &sources {
        assert_eq!(source.status_set_by, "migration:create_integration_catalog");
        // Only the degraded source says something, and never its own name.
        match source.id.as_str() {
            "pipedream" => {
                let copy = source.user_copy.as_deref().unwrap();
                assert!(!copy.to_lowercase().contains("pipedream"), "{copy}");
            }
            _ => assert_eq!(source.user_copy, None),
        }
    }

    let doubled = sqlx::query_scalar!(
        r#"SELECT integration_id AS "integration_id!" FROM integrations
           WHERE status IN ('healthy', 'degraded')
           GROUP BY integration_id HAVING count(*) > 1"#
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(
        doubled.is_empty(),
        "integrations with two serving rows: {doubled:?}"
    );

    let pipedream_not_deprecated = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integrations
           WHERE source = 'pipedream' AND status <> 'deprecated'"#
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(pipedream_not_deprecated, 0);
    let deprecated_elsewhere = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integrations
           WHERE source <> 'pipedream' AND status = 'deprecated'"#
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(deprecated_elsewhere, 0);

    // A product is reached through its parent's connection: the parent is a
    // row on the same source, never itself part of another, and a product
    // serves only where its parent does.
    let orphans = sqlx::query_scalar!(
        r#"SELECT product.integration_id AS "integration_id!"
           FROM integrations AS product
           LEFT JOIN integrations AS parent
                  ON parent.integration_id = product.part_of AND parent.source = product.source
           WHERE product.part_of IS NOT NULL
             AND (parent.integration_id IS NULL
                  OR parent.part_of IS NOT NULL
                  OR (product.status = 'healthy') <> (parent.status = 'healthy'))"#
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(orphans.is_empty(), "products off their parent: {orphans:?}");
    let products = sqlx::query_scalar!(
        r#"SELECT integration_id AS "integration_id!" FROM integrations
           WHERE part_of = 'google' ORDER BY integration_id"#
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(products, ["google_docs", "google_drive", "google_sheets"]);

    // Connect serves exactly what it serves in prod at the pinned revision.
    let serving: BTreeSet<String> = sqlx::query_scalar!(
        r#"SELECT source_app AS "source_app!" FROM integrations
           WHERE source = 'macro_connect' AND status = 'healthy' AND part_of IS NULL"#
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .collect();
    let prod: BTreeSet<String> = CONNECT_PROD
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect();
    assert!(!prod.is_empty());
    assert_eq!(serving, prod);

    // GitHub is the native link's alone.
    let github = sqlx::query!(
        r#"SELECT source AS "source!", status::text AS "status!" FROM integrations
           WHERE integration_id = 'github' AND status IN ('healthy', 'degraded')"#
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(github.len(), 1);
    assert_eq!(github[0].source, "native");

    // Connect's ids folded onto Macro's: `x-mcp` onto the vendor server `x`,
    // Connect's API-only Notion beside the MCP one.
    let folded = sqlx::query!(
        r#"SELECT source_app AS "source_app!", integration_id AS "integration_id!", status::text AS "status!"
           FROM integrations
           WHERE source = 'macro_connect' AND source_app IN ('notion', 'notion-mcp', 'coda-mcp', 'linear')
           ORDER BY source_app"#
    )
    .fetch_all(pool)
    .await
    .unwrap();
    let folded: Vec<(&str, &str)> = folded
        .iter()
        .map(|row| (row.source_app.as_str(), row.integration_id.as_str()))
        .collect();
    assert_eq!(
        folded,
        vec![
            ("coda-mcp", "coda"),
            ("linear", "linear"),
            ("notion", "notion_api"),
            ("notion-mcp", "notion"),
        ]
    );

    // Every vendor server of the built-in directory has its row on native,
    // under its own slug; the custom source (servers added by URL) has none.
    let unlisted = sqlx::query_scalar!(
        r#"SELECT app_slug AS "app_slug!" FROM mcp_overlays AS overlay
           WHERE app_slug <> 'github' AND NOT EXISTS (
               SELECT 1 FROM integrations
               WHERE source = 'native' AND integration_id = overlay.app_slug
                 AND source_app = overlay.app_slug)"#
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(
        unlisted.is_empty(),
        "vendor servers with no row: {unlisted:?}"
    );
    let custom =
        sqlx::query_scalar!(r#"SELECT count(*) AS "n!" FROM integrations WHERE source = 'custom'"#)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(custom, 0);

    // Every insert is in the history.
    let unrecorded = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integrations AS row
           WHERE NOT EXISTS (
               SELECT 1 FROM integration_catalog_history AS history
               WHERE history.integration_id = row.integration_id AND history.source = row.source
                 AND history.after = to_jsonb(row))"#
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(unrecorded, 0);
}

#[sqlx::test(migrations = false)]
async fn a_fresh_database_gets_the_target_catalog(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    migrator_before(SERVE_ONLY).run(&pool).await.unwrap();
    assert_target_state(&pool).await;
}

#[sqlx::test(migrations = false)]
async fn every_held_connection_keeps_a_row_through_its_source(pool: PgPool) {
    before_the_catalog(&pool).await;

    let started = Instant::now();
    migrator_before(SERVE_ONLY).run(&pool).await.unwrap();
    let took = started.elapsed();
    eprintln!("create_integration_catalog over production-shaped data: {took:?}");
    assert!(took < Duration::from_secs(10), "took {took:?}");

    assert_target_state(&pool).await;

    // Every (integration, source) a connection holds has a row: vendor
    // servers by their URL (a server added by URL needs none), Pipedream by
    // its slug (`slack_v2` is `slack`; the old `connect` rows are read by
    // nothing), the connector by its provider id folded onto Macro's id,
    // Nango and Composio by app id, the ones no list knows included.
    let missing = sqlx::query_scalar!(
        r#"SELECT DISTINCT held.source || ':' || held.app AS "held!"
           FROM (
               SELECT 'native' AS source, overlay.app_slug AS app
               FROM mcp_servers AS server
               JOIN mcp_overlays AS overlay ON overlay.server_url = server.url
               WHERE overlay.app_slug <> 'github'
               UNION ALL
               SELECT 'pipedream', CASE app_slug WHEN 'slack_v2' THEN 'slack' ELSE app_slug END
               FROM pipedream_mcp_connections WHERE provider = 'pipedream'
               UNION ALL
               SELECT 'macro_connect', coalesce(
                   (SELECT integration_id FROM integrations
                    WHERE source = 'macro_connect' AND source_app = held.provider_id),
                   held.provider_id)
               FROM connector_connections AS held
               UNION ALL SELECT 'nango', app_slug FROM nango_connections
               UNION ALL SELECT 'composio', CASE app_slug WHEN 'slack_v2' THEN 'slack'
                                                          ELSE app_slug END
               FROM composio_connections
           ) AS held
           WHERE NOT EXISTS (
               SELECT 1 FROM integrations
               WHERE source = held.source AND integration_id = held.app)"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(missing.is_empty(), "held apps with no row: {missing:?}");

    // Every connector connection names a source app with a row.
    let unrouted = sqlx::query_scalar!(
        r#"SELECT DISTINCT provider_id FROM connector_connections AS held
           WHERE NOT EXISTS (
               SELECT 1 FROM integrations
               WHERE source = 'macro_connect' AND source_app = held.provider_id)"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert!(
        unrouted.is_empty(),
        "connector providers with no row: {unrouted:?}"
    );

    let outside_snapshot = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integrations
           WHERE source = 'pipedream' AND integration_id LIKE 'held_outside_snapshot_%'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(outside_snapshot, 548);

    // Slack has one Pipedream row, at the slug Pipedream lists, and no
    // integration is named by the alias.
    let slack = sqlx::query_scalar!(
        r#"SELECT source_app AS "source_app!" FROM integrations WHERE integration_id = 'slack' AND source = 'pipedream'"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(slack, vec!["slack_v2".to_owned()]);
    let aliases = sqlx::query_scalar!(
        r#"SELECT count(*) AS "n!" FROM integrations WHERE integration_id = 'slack_v2'"#
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(aliases, 0);

    // A held Nango connection names the key it was made under; Composio's
    // toolkit is its own slug. Nango serves Slack (nothing above it does),
    // but its source is deprecating until turned on.
    let keys = sqlx::query!(
        r#"SELECT integration_id AS "integration_id!", source AS "source!", source_app AS "source_app!",
                  status::text AS "status!"
           FROM integrations
           WHERE (source = 'nango' AND integration_id IN ('gmail', 'slack', 'nango_only_app'))
              OR (source = 'composio' AND integration_id IN ('google_drive', 'linear', 'slack'))
           ORDER BY source, integration_id"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let keys: Vec<(&str, &str, &str, &str)> = keys
        .iter()
        .map(|row| {
            (
                row.source.as_str(),
                row.integration_id.as_str(),
                row.source_app.as_str(),
                row.status.as_str(),
            )
        })
        .collect();
    assert_eq!(
        keys,
        vec![
            // Connect's Drive serves it.
            ("composio", "google_drive", "googledrive", "deprecating"),
            ("composio", "linear", "linear", "deprecating"),
            // Held as `slack_v2`: the row keeps the connection's own slug.
            ("composio", "slack", "slack_v2", "deprecating"),
            ("nango", "gmail", "google-mail", "healthy"),
            ("nango", "nango_only_app", "nango-only-app", "healthy"),
            ("nango", "slack", "slack", "healthy"),
        ]
    );

    // Agents pinned to a re-keyed Connect id follow it; a pin they already
    // had under the new id is kept once.
    let pins = sqlx::query!(
        r#"SELECT right(bot_id::text, 1) AS "bot!", app_slug FROM agent_mcp_servers
           ORDER BY bot_id, app_slug"#
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    let pins: Vec<(&str, &str)> = pins
        .iter()
        .map(|pin| (pin.bot.as_str(), pin.app_slug.as_str()))
        .collect();
    assert_eq!(
        pins,
        vec![
            ("1", "coda"),
            ("1", "linear"),
            ("2", "notion"),
            ("3", "notion"),
        ]
    );
}

#[sqlx::test(migrations = false)]
async fn the_seed_locks_no_existing_table_beyond_reading_it(pool: PgPool) {
    before_the_catalog(&pool).await;

    let mut transaction = pool.begin().await.unwrap();
    sqlx::raw_sql(MIGRATION)
        .execute(&mut *transaction)
        .await
        .unwrap();
    let locks = sqlx::query!(
        r#"SELECT relation::regclass::text AS "relation!", mode AS "mode!"
           FROM pg_locks
           WHERE pid = pg_backend_pid() AND locktype = 'relation'
           ORDER BY 1, 2"#
    )
    .fetch_all(&mut *transaction)
    .await
    .unwrap();
    transaction.rollback().await.unwrap();

    let new_tables = [
        "sources",
        "integrations",
        "integration_catalog_history",
        "integrations_one_serving",
    ];
    // The re-pinned agents: row locks on the few pins it rewrites, which
    // block no reader and no other agent's writes.
    let rewritten = ["agent_mcp_servers", "agent_mcp_servers_pkey"];
    let mut beyond_reads: Vec<String> = locks
        .iter()
        .filter(|lock| {
            !new_tables.iter().any(|table| {
                lock.relation == *table || lock.relation.starts_with(&format!("{table}_"))
            })
        })
        .filter(|lock| {
            !(rewritten.contains(&lock.relation.as_str()) && lock.mode == "RowExclusiveLock")
        })
        .filter(|lock| lock.mode != "AccessShareLock")
        .map(|lock| format!("{} {}", lock.relation, lock.mode))
        .collect();
    // pg_locks reads itself; the new tables' TOAST relations are new too.
    beyond_reads.retain(|lock| !lock.starts_with("pg_"));
    assert!(
        beyond_reads.is_empty(),
        "locks beyond reads: {beyond_reads:?}"
    );

    let read: Vec<&str> = locks
        .iter()
        .filter(|lock| lock.mode == "AccessShareLock")
        .map(|lock| lock.relation.as_str())
        .collect();
    for table in [
        "mcp_overlays",
        "pipedream_mcp_connections",
        "connector_connections",
        "nango_connections",
        "composio_connections",
    ] {
        assert!(read.contains(&table), "{table} not read: {read:?}");
    }
}

/// Over production-shaped data, the catalog then serves exactly Connect's
/// apps, GitHub and the Composio apps Connect does not serve; nothing is
/// deleted, every change is in the history, and the down migration restores
/// what served before.
#[sqlx::test(migrations = false)]
async fn the_catalog_serves_only_connect_github_and_composios_list(pool: PgPool) {
    before_the_catalog(&pool).await;
    migrator_before(SERVE_ONLY).run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_serve_only_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let through = migrator_through(SERVE_ONLY);
    through.run(&pool).await.unwrap();
    // The assertions compare against a snapshot table the schema doesn't
    // have, so they are a runtime fixture rather than checked macros.
    sqlx::raw_sql(include_str!("catalog_serve_only_after.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.undo(&pool, SERVE_ONLY - 1).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_serve_only_reverted.sql"))
        .execute(&pool)
        .await
        .unwrap();

    // And forward again.
    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_serve_only_after.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

/// Then Composio serves only Slack: Google Calendar and Meet stop
/// (deprecating, nothing deleted), and the down migration serves them again.
#[sqlx::test(migrations = false)]
async fn composio_then_serves_only_slack(pool: PgPool) {
    before_the_catalog(&pool).await;
    migrator_before(SERVE_ONLY).run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_serve_only_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let through = migrator_through(SLACK_ONLY);
    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_slack_only_after.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.undo(&pool, SLACK_ONLY - 1).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_slack_only_reverted.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

/// Then Composio serves Meta Ads beside what served before, through a row
/// it adds and records; the down migration stops it again (deprecating, not
/// deleted).
#[sqlx::test(migrations = false)]
async fn composio_then_serves_meta_ads(pool: PgPool) {
    before_the_catalog(&pool).await;
    migrator_before(META_ADS).run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_meta_ads_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let through = migrator_through(META_ADS);
    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_meta_ads_after.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.undo(&pool, META_ADS - 1).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_meta_ads_reverted.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

/// Then Composio's Slack row names the `slackbot` toolkit, recorded, with
/// every status as before; the down migration puts `slack` back. Over a
/// fresh database, whose Composio Slack row names the `slack` toolkit as
/// dev's and prod's did (the production-shaped connections of
/// `before_the_catalog` hold Composio's `slack_v2`, which the seed names it
/// by instead).
#[sqlx::test(migrations = false)]
async fn composio_slack_then_names_slackbot(pool: PgPool) {
    sqlx::raw_sql(EMPTY_PUBLIC_SCHEMA)
        .execute(&pool)
        .await
        .unwrap();
    migrator_before(SLACKBOT).run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_slackbot_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let through = migrator_through(SLACKBOT);
    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_slackbot_after.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.undo(&pool, SLACKBOT - 1).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_slackbot_reverted.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

/// Over production-shaped data, the split keeps every row as it was (in
/// integration_sources, and through the view `integrations`), names every
/// integration but a product once in integration_apps, recorded; code from
/// before it still reads and writes the catalog through the view; the down
/// migration restores the table, and the split runs again.
#[sqlx::test(migrations = false)]
async fn the_catalog_splits_into_integrations_and_their_sources(pool: PgPool) {
    before_the_catalog(&pool).await;
    migrator_before(SPLIT).run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_split_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let through = migrator_through(SPLIT);
    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_split_after.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let mut transaction = pool.begin().await.unwrap();
    sqlx::raw_sql(include_str!("catalog_split_old_code.sql"))
        .execute(&mut *transaction)
        .await
        .unwrap();
    transaction.rollback().await.unwrap();

    through.undo(&pool, SPLIT - 1).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_split_reverted.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_split_after.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

/// Over production-shaped connections in every store, keying them by
/// integration names each one's integration (NULL for a product or a key no
/// catalog row names), references integration_apps, keeps code from before
/// it writing (its trigger names the integration) and refuses a product; the
/// down migration drops it all, and it runs again.
#[sqlx::test(migrations = false)]
async fn connection_stores_are_keyed_by_integration(pool: PgPool) {
    before_the_catalog(&pool).await;
    migrator_before(CONNECTION_KEYS).run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("connection_keys_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let through = migrator_through(CONNECTION_KEYS);
    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("connection_keys_after.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let mut transaction = pool.begin().await.unwrap();
    sqlx::raw_sql(include_str!("connection_keys_old_code.sql"))
        .execute(&mut *transaction)
        .await
        .unwrap();
    transaction.rollback().await.unwrap();

    through.undo(&pool, CONNECTION_KEYS - 1).await.unwrap();
    sqlx::raw_sql(include_str!("connection_keys_reverted.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("connection_keys_after.sql"))
        .execute(&pool)
        .await
        .unwrap();
}

/// Then Macro Connect's Microsoft and its products stop serving (deprecating,
/// nothing deleted, every other row as before), recorded with the reason;
/// the down migration serves them again, and it runs again.
#[sqlx::test(migrations = false)]
async fn macro_connect_microsoft_is_then_not_offered(pool: PgPool) {
    before_the_catalog(&pool).await;
    migrator_before(MICROSOFT_OFF).run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_microsoft_off_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let through = migrator_through(MICROSOFT_OFF);
    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_microsoft_off_after.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.undo(&pool, MICROSOFT_OFF - 1).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_microsoft_off_reverted.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.run(&pool).await.unwrap();
}

/// Over production-shaped connections, dropping the products deletes every
/// product row (recorded), keys every connection (a product's by its
/// integration, a key nothing names by an app of its own) NOT NULL, keeps
/// code from before it writing connections and the catalog (the trigger
/// names a product's integration) while refusing a product row; the down
/// migration restores the rows and the keys, and it runs again.
#[sqlx::test(migrations = false)]
async fn the_catalog_drops_its_products(pool: PgPool) {
    before_the_catalog(&pool).await;
    migrator_before(CONNECTION_KEYS).run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("connection_keys_before.sql"))
        .execute(&pool)
        .await
        .unwrap();
    migrator_before(DROP_PRODUCTS).run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_drop_products_before.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let through = migrator_through(DROP_PRODUCTS);
    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_drop_products_after.sql"))
        .execute(&pool)
        .await
        .unwrap();

    let mut transaction = pool.begin().await.unwrap();
    sqlx::raw_sql(include_str!("catalog_drop_products_old_code.sql"))
        .execute(&mut *transaction)
        .await
        .unwrap();
    transaction.rollback().await.unwrap();

    through.undo(&pool, DROP_PRODUCTS - 1).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_drop_products_reverted.sql"))
        .execute(&pool)
        .await
        .unwrap();

    through.run(&pool).await.unwrap();
    sqlx::raw_sql(include_str!("catalog_drop_products_after.sql"))
        .execute(&pool)
        .await
        .unwrap();
}
