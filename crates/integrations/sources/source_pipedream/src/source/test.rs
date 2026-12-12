use super::*;
use integrations_core::models::{ConnectRedirect, ConnectingFor, ConnectorId};
use integrations_core::source::ConnectTarget;
use macro_db_migrator::MACRO_DB_MIGRATIONS;
use sqlx::PgPool;
use upstream_error::UpstreamError;

const USER: &str = "macro|owner@example.com";

fn user() -> UserId {
    UserId::parse_from_str(USER).unwrap()
}

fn key(slug: &str) -> ConnectorKey {
    ConnectorKey::App(ConnectorId::parse(slug).unwrap())
}

fn source_app(slug: &str) -> SourceAppId {
    SourceAppId::parse(slug).unwrap()
}

async fn insert(pool: &PgPool, slug: &str, account: &str, enabled: bool, provider: &str) {
    sqlx::query!(
        "INSERT INTO pipedream_mcp_connections (user_id, app_slug, server_name, account_id, enabled, provider) VALUES ($1, $2, $3, $4, $5, $6)",
        USER,
        slug,
        format!("{slug} name"),
        account,
        enabled,
        provider,
    )
    .execute(pool)
    .await
    .unwrap();
}

fn source(pool: &PgPool) -> PipedreamSource {
    let snapshot = ShippedMetadata::parse(
        r#"{
            "linear": {"name": "Linear", "description": "Issues.", "icon_url": "https://linear.example/icon.png", "categories": ["Productivity"]},
            "slack_v2": {"name": "Slack", "description": null, "icon_url": null}
        }"#,
    )
    .unwrap();
    PipedreamSource::new(PipedreamRepo::new(pool.clone()), &snapshot)
}

fn is_unavailable(report: &Report) -> bool {
    report
        .iter_reports()
        .any(|report| report.downcast_current_context::<UpstreamError>().is_some())
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn it_declares_a_third_party_provider_and_lists_its_snapshot(pool: PgPool) {
    let source = source(&pool);

    let info = source.info();
    assert_eq!(info.id.as_str(), "pipedream");
    assert_eq!(info.provider.name, "Pipedream");
    assert!(info.provider.third_party);
    assert!(info.api.downloads);

    let apps = source.apps().await.unwrap();
    let ids: Vec<&str> = apps.iter().map(|app| app.id.as_str()).collect();
    assert_eq!(ids, ["linear", "slack_v2"]);
    assert_eq!(apps[0].name.as_deref(), Some("Linear"));
    assert!(apps[0].endpoints.contains(&EndpointName::api()));
    assert!(apps[0].endpoints.contains(&EndpointName::mcp()));
    // Every app has an icon: the snapshot's, else a monogram of its name.
    assert_eq!(apps[0].icon.as_str(), "https://linear.example/icon.png");
    assert_eq!(
        apps[1].icon,
        integrations_outbound::icons::monogram("Slack")
    );
}

/// The user's Pipedream rows are listed, never another provider's, and a
/// row under an old slug also names the slug it folds to.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn it_lists_the_users_rows_from_macros_table(pool: PgPool) {
    insert(&pool, "linear", "apn_linear", true, "pipedream").await;
    insert(&pool, "slack_v2", "apn_slack", false, "pipedream").await;
    insert(&pool, "notion", "notion", true, "connect").await;

    let connections = source(&pool).connections(&user()).await.unwrap();

    assert_eq!(connections.len(), 2);
    let linear = &connections[0];
    assert_eq!(linear.key, key("linear"));
    assert_eq!(linear.id.as_str(), "apn_linear");
    assert_eq!(linear.apps, [source_app("linear")]);
    assert_eq!(linear.name, "linear name");
    assert!(linear.enabled);
    let slack = &connections[1];
    assert_eq!(slack.key, key("slack_v2"));
    assert_eq!(slack.apps, [source_app("slack_v2"), source_app("slack")]);
    assert!(!slack.enabled);
}

/// A row under a slug Pipedream also listed its app under Macro's id is
/// listed only as that app, and is removed under its own slug.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_folded_slug_is_listed_as_the_app_it_folds_onto(pool: PgPool) {
    insert(&pool, "linear_app", "apn_linear", true, "pipedream").await;
    let source = source(&pool);

    let connections = source.connections(&user()).await.unwrap();
    assert_eq!(connections.len(), 1);
    assert_eq!(connections[0].key, key("linear_app"));
    assert_eq!(connections[0].apps, [source_app("linear")]);

    source
        .remove(&user(), &key("linear_app"), RemoveMode::BestEffort)
        .await
        .unwrap();
    assert!(source.connections(&user()).await.unwrap().is_empty());
}

/// Nothing a connection does reaches Pipedream: dialing, addressing and
/// calling fail as unavailable, with who would have served the call.
#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn every_call_fails_as_unavailable(pool: PgPool) {
    insert(&pool, "linear", "apn_linear", true, "pipedream").await;
    let connection = source(&pool).connections(&user()).await.unwrap().remove(0);

    let mcp = connection.mcp.unwrap();
    assert!(is_unavailable(&mcp.dial().await.err().unwrap()));
    assert!(is_unavailable(&mcp.upstream().await.unwrap_err()));

    let api = connection.api.unwrap();
    assert_eq!(api.traits().identity, Some("apn_linear"));
    let request = ApiRequest {
        method: http::Method::GET,
        url: "https://api.linear.example/viewer".to_owned(),
        headers: http::HeaderMap::new(),
        body: None,
    };
    let refused = api.call(request).await.unwrap_err();
    assert_eq!(refused.by.source, ID);
    assert_eq!(refused.by.app, source_app("linear"));
    assert!(is_unavailable(&refused.value));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn connecting_is_refused_and_no_flow_is_ever_finished(pool: PgPool) {
    let source = source(&pool);
    let app = source_app("linear");

    let refused = source
        .connect(ConnectRequest {
            user: &user(),
            target: ConnectTarget::App(&app),
            connecting: ConnectingFor::Themselves,
        })
        .await
        .unwrap_err();
    assert!(is_unavailable(&refused));

    let redirect = ConnectRedirect {
        state: "state".to_owned(),
        code: Some("code".to_owned()),
        iss: None,
        error: None,
    };
    let finish = Finish::Redirect {
        redirect: &redirect,
        may_finish: None,
    };
    assert_eq!(source.finish(finish).await.unwrap(), None);
    let returned = Finish::Returned {
        user: &user(),
        app: &app,
    };
    assert_eq!(source.finish(returned).await.unwrap(), None);
}

#[sqlx::test(
    migrator = "MACRO_DB_MIGRATIONS",
    fixtures(path = "../../../../integrations/outbound/fixtures", scripts("users"))
)]
async fn a_held_row_is_toggled_renamed_and_removed_without_revoking(pool: PgPool) {
    insert(&pool, "linear", "apn_linear", true, "pipedream").await;
    let source = source(&pool);

    source
        .update(&user(), &key("linear"), &ConnectionChange::Enabled(false))
        .await
        .unwrap();
    source
        .update(
            &user(),
            &key("linear"),
            &ConnectionChange::Name("Mine".to_owned()),
        )
        .await
        .unwrap();
    let held = source.connections(&user()).await.unwrap().remove(0);
    assert!(!held.enabled);
    assert_eq!(held.name, "Mine");

    let missing = source
        .update(&user(), &key("notion"), &ConnectionChange::Enabled(true))
        .await
        .unwrap_err();
    assert!(matches!(
        missing.downcast_current_context::<SourceRefusal>(),
        Some(SourceRefusal::NotFound(_))
    ));

    // Account closure deletes it too: nothing is revocable.
    let removal = source
        .remove(&user(), &key("linear"), RemoveMode::MustRevoke)
        .await
        .unwrap();
    assert_eq!(removal.revocation, Some(VendorRevocation::NotRevocable));
    assert!(source.connections(&user()).await.unwrap().is_empty());
}
