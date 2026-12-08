use super::*;
use macro_db_migrator::MACRO_DB_MIGRATIONS;

/// The seeded table comes back as the domain's overlays: any spelling of an
/// overlaid app's server finds it, and a server the table does not list is
/// no app.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn reads_the_overlay_table(pool: PgPool) {
    let overlays = PgOverlayCatalog::new(pool).overlays().await.unwrap();

    let sentry = ConnectorId::parse("sentry").unwrap();
    assert!(
        overlays
            .apps_at(&ServerUrl::parse("https://mcp.sentry.dev/mcp/").unwrap())
            .any(|app| *app == sentry)
    );
    assert!(
        overlays
            .apps_at(&ServerUrl::parse("https://tools.example.com/mcp").unwrap())
            .next()
            .is_none()
    );
}
