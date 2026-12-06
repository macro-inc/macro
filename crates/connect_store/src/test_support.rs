//! Test databases on a shared Postgres server, and the rows tests seed.

use std::str::FromStr as _;

use sqlx::{
    Connection as _, Executor as _, PgConnection, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};

use uuid::Uuid;

use crate::MIGRATOR;

/// A database of its own for one test, migrated, dropped with it.
pub struct TestDatabase {
    name: String,
    admin_options: PgConnectOptions,
    pool: PgPool,
}

impl TestDatabase {
    /// Creates and migrates a database on the server `DATABASE_URL` names.
    pub async fn new() -> Self {
        #[expect(
            clippy::disallowed_methods,
            reason = "test databases must use the process DATABASE_URL supplied by the test runner"
        )]
        let url =
            std::env::var("DATABASE_URL").expect("DATABASE_URL is required for database tests");
        let options = PgConnectOptions::from_str(&url).unwrap();
        let admin_options = options.clone().database("postgres");
        let name = format!("connect_test_{}", uuid::Uuid::now_v7().simple());
        let mut admin = PgConnection::connect_with(&admin_options).await.unwrap();
        admin
            .execute(format!("CREATE DATABASE {name} WITH TEMPLATE template0").as_str())
            .await
            .unwrap();

        // Every test has its own database on one shared server: CI's Postgres
        // takes 100 connections, and the default pool of 10 per test runs out.
        let pool = PgPoolOptions::new()
            .max_connections(3)
            .connect_lazy_with(options.database(&name));
        let database = Self {
            name,
            admin_options,
            pool,
        };
        MIGRATOR.run(&database.pool).await.unwrap();
        database
    }

    /// A pool on this test's database.
    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

impl Drop for TestDatabase {
    fn drop(&mut self) {
        let name = self.name.clone();
        let options = self.admin_options.clone();
        let result = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .unwrap();
            runtime.block_on(async move {
                let mut admin = PgConnection::connect_with(&options).await?;
                admin
                    .execute(format!("DROP DATABASE {name} WITH (FORCE)").as_str())
                    .await?;
                Ok::<(), sqlx::Error>(())
            })
        })
        .join();
        match result {
            Ok(Ok(())) => {}
            other if std::thread::panicking() => {
                eprintln!("test database cleanup failed: {other:?}")
            }
            other => panic!("test database cleanup failed: {other:?}"),
        }
    }
}

/// A customer named `name`.
#[expect(
    clippy::disallowed_methods,
    reason = "tests seed Connect's own database with runtime-checked queries"
)]
pub async fn seed_customer(pool: &PgPool, name: &str) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query("INSERT INTO customers (id, name) VALUES ($1, $2)")
        .bind(id)
        .bind(name)
        .execute(pool)
        .await
        .unwrap();
    id
}

/// An active connection with no grant.
#[expect(
    clippy::disallowed_methods,
    reason = "tests seed Connect's own database with runtime-checked queries"
)]
pub async fn seed_connection(
    pool: &PgPool,
    customer_id: Uuid,
    user_id: &str,
    app_id: &str,
) -> Uuid {
    let id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO connections (id, customer_id, external_user_id, app_id, status, scopes) \
         VALUES ($1, $2, $3, $4, 'active', '{}')",
    )
    .bind(id)
    .bind(customer_id)
    .bind(user_id)
    .bind(app_id)
    .execute(pool)
    .await
    .unwrap();
    id
}
