//! Macro Connect's own Postgres database: its migrations, and the adapters
//! that implement every context's storage port over it.

use std::time::Duration;

use connect_core::domain::Error;
use sqlx::{PgPool, postgres::PgPoolOptions};

mod account_store;
mod admin_store;
mod funnel_store;
mod oauth_store;
mod postgres_repository;
mod slack_home_store;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;

pub use admin_store::PgAdminStore;
pub use postgres_repository::PostgresRepository;
pub(crate) use postgres_repository::new_key;
pub use slack_home_store::PgSlackHomeStore;

/// Connect's migrations, run at startup.
pub static MIGRATOR: sqlx::migrate::Migrator = sqlx::migrate!("./migrations");

/// Connections per task. Infra runs at most `maxTasks` tasks (infra/stacks/macro-connect/index.ts)
/// on a database that allows about 190, so this times that stays under it
/// with room for migrations and an operator's psql.
pub const POOL_SIZE: u32 = 32;
/// A request waiting longer than this for a connection fails rather than
/// stacking up behind a stuck one until the load balancer gives up.
pub const POOL_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);

/// The service's pool: [`POOL_SIZE`] connections, each waited on for at most
/// [`POOL_ACQUIRE_TIMEOUT`].
pub async fn pool(database_url: &str) -> Result<PgPool, sqlx::Error> {
    PgPoolOptions::new()
        .max_connections(POOL_SIZE)
        .acquire_timeout(POOL_ACQUIRE_TIMEOUT)
        .connect(database_url)
        .await
}

fn storage(error: sqlx::Error) -> Error {
    Error::Storage(rootcause::Report::new(error).into_dynamic())
}
