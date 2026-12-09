//! Resolve and verify the selected database before connecting.

use std::{ffi::OsString, io, path::Path};

use hosted_runtimes_outbound::pg::PgComputerRepo;
use rootcause::{Report, report};
use sqlx::{
    ConnectOptions as _,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use tracing_subscriber::{EnvFilter, Layer as _, filter::filter_fn, layer::SubscriberExt as _};
use url::Url;
use zeroize::Zeroizing;

// The same regional RDS bundle pinned by the database collector.
const RDS_CA: &[u8] = include_bytes!("rds-us-east-1-bundle.pem");
const DATABASE: &str = "macrodb";
// RDS instance names are unique only within an account and region. Bind the
// supplied endpoint to the DNS namespace of the dev database's RDS account.
const DEV_RDS_DOMAIN: &str = "ctkwyjgndnfr.us-east-1.rds.amazonaws.com";

pub(super) fn check_process_overrides(
    keys: impl IntoIterator<Item = OsString>,
) -> Result<(), Report> {
    for key in keys {
        let key = key.to_string_lossy();
        if key.starts_with("PG")
            || key.starts_with("AWS_ENDPOINT_URL")
            || matches!(
                key.as_ref(),
                "DATABASE_URL" | "LOCAL_AWS_URL" | "LOG_SENSITIVE_BODIES"
            )
        {
            return Err(report!(
                "unset {key:?} to use the selected deployment's configuration"
            ));
        }
    }
    Ok(())
}

pub(super) fn load_options(path: &Path, instance: &str) -> Result<PgConnectOptions, Report> {
    let value = Zeroizing::new(
        std::fs::read_to_string(path)
            .map_err(|error| report!("could not read the database URL file: {}", error.kind()))?,
    );
    database_options(value.trim(), instance)
}

pub(super) fn database_options(value: &str, instance: &str) -> Result<PgConnectOptions, Report> {
    // The URL parser normalizes embedded tabs and line breaks.
    if value
        .bytes()
        .any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
    {
        return Err(report!(
            "database URL file must contain a single PostgreSQL URL"
        ));
    }
    let url =
        Url::parse(value).map_err(|_| report!("invalid PostgreSQL URL in database URL file"))?;
    let Some(host) = url
        .host_str()
        .filter(|host| host.split_once('.') == Some((instance, DEV_RDS_DOMAIN)))
    else {
        return Err(report!(
            "database URL must point to the {instance} RDS primary"
        ));
    };
    let Some(password) = url.password().filter(|password| !password.is_empty()) else {
        return Err(report!("database URL is missing a PostgreSQL password"));
    };
    if !matches!(url.scheme(), "postgres" | "postgresql")
        || url.port().unwrap_or(5432) != 5432
        || url.path() != "/macrodb"
        || url.username().is_empty()
        || !matches!(
            url.query(),
            None | Some("sslmode=require" | "sslmode=verify-full")
        )
        || url.fragment().is_some()
    {
        return Err(report!("database URL has unsupported connection fields"));
    }

    // Build options only from validated fields. SQLx never interprets URL
    // query parameters, or reads pgpass.
    let username = urlencoding::decode(url.username())
        .map_err(|_| report!("invalid PostgreSQL username encoding"))?;
    let password = Zeroizing::new(
        urlencoding::decode(password)
            .map_err(|_| report!("invalid PostgreSQL password encoding"))?
            .into_owned(),
    );
    if username.contains('\0') || password.contains('\0') {
        return Err(report!("invalid PostgreSQL credential encoding"));
    }

    Ok(PgConnectOptions::new_without_pgpass()
        .host(host)
        .port(5432)
        .username(&username)
        .password(&password)
        .database(DATABASE)
        .ssl_mode(PgSslMode::VerifyFull)
        .ssl_root_cert_from_pem(RDS_CA.to_vec())
        .application_name("image-upgrade")
        .disable_statement_logging())
}

pub(super) async fn connect(options: PgConnectOptions) -> Result<PgComputerRepo, Report> {
    tracing::debug!("connecting to the verified dev database");
    let pool = PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await
        .map_err(|_| report!("could not connect to the selected dev database"))?;
    Ok(PgComputerRepo::new(pool))
}

pub(super) fn subscriber(filter: EnvFilter) -> impl tracing::Subscriber + Send + Sync {
    // RUST_LOG can change verbosity, but cannot enable dependency events.
    let cli_target = filter_fn(|metadata| {
        let target = metadata.target();
        target == "image_upgrade" || target.starts_with("image_upgrade::")
    });
    tracing_subscriber::registry().with(
        tracing_subscriber::fmt::layer()
            .with_writer(io::stderr)
            .with_filter(filter)
            .with_filter(cli_target),
    )
}

pub(super) fn init_tracing(filter: EnvFilter) {
    tracing::subscriber::set_global_default(subscriber(filter))
        .expect("image-upgrade installs its only tracing subscriber at startup");
}

#[cfg(test)]
pub(super) mod test {
    use super::*;

    pub(crate) const DEV_DSN: &str = concat!(
        "postgres://operator:password-placeholder",
        "@macro-db-dev.ctkwyjgndnfr.us-east-1.rds.amazonaws.com/macrodb"
    );

    #[test]
    fn always_verifies_full_tls_for_dev_rds() {
        for suffix in ["", "?sslmode=require", "?sslmode=verify-full"] {
            let options = database_options(&format!("{DEV_DSN}{suffix}"), "macro-db-dev").unwrap();
            assert_eq!(
                options.get_host(),
                "macro-db-dev.ctkwyjgndnfr.us-east-1.rds.amazonaws.com"
            );
            assert_eq!(options.get_database(), Some("macrodb"));
            assert_eq!(options.get_port(), 5432);
            assert!(options.get_socket().is_none());
            assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
        }
    }

    #[test]
    fn rejects_cross_environment_and_overrides_without_credentials() {
        for value in [
            DEV_DSN.replace("macro-db-dev", "macro-db-prod"),
            DEV_DSN.replace("macro-db-dev", "macro-db-\ndev"),
            DEV_DSN.replace("macro-db-dev", "macro-db-dev-read-replica"),
            DEV_DSN.replace("ctkwyjgndnfr", "anotheraccount"),
            DEV_DSN.replace("us-east-1", "us-west-2"),
            DEV_DSN.replace(
                "macro-db-dev.ctkwyjgndnfr.us-east-1.rds.amazonaws.com",
                "localhost",
            ),
            DEV_DSN.replace("amazonaws.com", "amazonaws.com.example.org"),
            DEV_DSN.replace("/macrodb", ":6432/macrodb"),
            DEV_DSN.replace("/macrodb", "/other"),
            DEV_DSN.replace("postgres:", "https:"),
            DEV_DSN.replace("password-placeholder", "%00password-placeholder"),
            format!("{DEV_DSN}#password-placeholder"),
            format!("{DEV_DSN}?sslmode=disable"),
            format!("{DEV_DSN}?sslmode=require&host=example.org"),
            format!("{DEV_DSN}?sslmode=verify-full&sslrootcert=other.pem"),
            format!("{DEV_DSN}?options=-c+search_path%3Dother"),
            format!("{DEV_DSN}?sslmode=require&sslmode=require"),
            "postgres://operator:password-placeholder@[invalid]/macrodb".to_string(),
        ] {
            let error = database_options(&value, "macro-db-dev").err().unwrap();
            assert!(!format!("{error:?}").contains("password-placeholder"));
            assert!(!format!("{error:?}").contains("operator"));
        }
    }

    #[test]
    fn refuses_ambient_overrides_even_if_their_values_are_empty() {
        for key in [
            "DATABASE_URL",
            "PGHOST",
            "PGPASSFILE",
            "PGSSLMODE",
            "PGFUTURE",
            "LOG_SENSITIVE_BODIES",
            "AWS_ENDPOINT_URL_RDS",
            "LOCAL_AWS_URL",
        ] {
            let error = check_process_overrides([key.into()]).unwrap_err();
            assert!(error.to_string().contains(key));
        }
        assert!(
            check_process_overrides(["TERM".into(), "RUST_LOG".into(), "pg_local".into()]).is_ok()
        );
    }

    #[test]
    fn trace_filter_keeps_dependency_events_disabled() {
        let filter = EnvFilter::new("trace,aws_sdk_rds=trace,smithy=trace,http=trace,sqlx=trace");
        tracing::subscriber::with_default(subscriber(filter), || {
            assert!(tracing::enabled!(tracing::Level::TRACE));
            assert!(!tracing::enabled!(target: "aws_sdk_rds", tracing::Level::TRACE));
            assert!(!tracing::enabled!(target: "aws_smithy_runtime", tracing::Level::TRACE));
            assert!(!tracing::enabled!(target: "smithy", tracing::Level::TRACE));
            assert!(!tracing::enabled!(target: "http", tracing::Level::TRACE));
            assert!(!tracing::enabled!(target: "sqlx::query", tracing::Level::TRACE));
        });
    }
}
