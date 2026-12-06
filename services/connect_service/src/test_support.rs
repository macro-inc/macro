use std::str::FromStr as _;

use sqlx::{
    Connection as _, Executor as _, PgConnection, PgPool,
    postgres::{PgConnectOptions, PgPoolOptions},
};

use crate::outbound::MIGRATOR;

/// The test deployments' TOTP secret for the operator API (RFC 6238's own).
pub const OPERATOR_TOTP_SECRET: &str = "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ";

pub fn operator_totp() -> std::sync::Arc<connect_platform::Totp> {
    std::sync::Arc::new(connect_platform::Totp::from_base32(OPERATOR_TOTP_SECRET).unwrap())
}

/// The operator API's second factor right now.
pub fn operator_otp() -> String {
    operator_totp().code_at(connect_platform::now_secs())
}

pub struct TestDatabase {
    name: String,
    admin_options: PgConnectOptions,
    pool: PgPool,
}

impl TestDatabase {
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

/// Where a submitted connect form's answer navigates on to: the URL in its
/// `<meta http-equiv="refresh">`, unescaped, or `None` for any other page.
pub fn onward_url(html: &str) -> Option<String> {
    let start = html.find(r#"<meta http-equiv="refresh" content="0;url="#)?;
    let rest = &html[start + r#"<meta http-equiv="refresh" content="0;url="#.len()..];
    let url = &rest[..rest.find('"')?];
    Some(html_escape::decode_html_entities(url).into_owned())
}
