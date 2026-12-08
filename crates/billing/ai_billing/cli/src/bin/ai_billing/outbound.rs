#[cfg(test)]
mod test;

use rootcause::{Report, report};
use secretsmanager_client::{SecretManager, SecretsManager};
use sqlx::{
    PgPool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
};
use url::Url;

// AWS's us-east-1 RDS bundle, also pinned by the database collector.
const RDS_CA: &[u8] = include_bytes!("outbound/rds-us-east-1-bundle.pem");
const UNSUPPORTED_PG_ENV: [&str; 3] = ["PGSSLCERT", "PGSSLKEY", "PGOPTIONS"];

pub(crate) async fn connect(secret_id: &str) -> Result<PgPool, Report> {
    if macro_aws_config::is_local_aws() {
        return Err(report!(
            "Unset LOCAL_AWS_URL to use the selected deployment."
        ));
    }

    let config = macro_aws_config::get_macro_aws_config().await;
    let secrets = SecretsManager::new(aws_sdk_secretsmanager::Client::new(&config));
    let url = secrets.get_secret_value(secret_id).await?;
    let options = parse_connection(&url)?;
    Ok(PgPoolOptions::new()
        .max_connections(2)
        .connect_with(options)
        .await?)
}

fn parse_connection(value: &str) -> Result<PgConnectOptions, Report> {
    let url = Url::parse(value.trim())
        .map_err(|_| report!("The selected database secret must contain a PostgreSQL URL."))?;
    let host = url.host_str().filter(|host| !host.contains('%'));
    let password = url.password().filter(|password| !password.is_empty());
    let database = url.path().trim_start_matches('/');
    let (Some(host), Some(password)) = (host, password) else {
        return Err(report!(
            "The selected database secret must specify a TCP host, database, user and password."
        ));
    };
    if !matches!(url.scheme(), "postgres" | "postgresql")
        || url.username().is_empty()
        || database.is_empty()
    {
        return Err(report!(
            "The selected database secret must specify a TCP host, database, user and password."
        ));
    }

    if url
        .query_pairs()
        .any(|(key, _)| !matches!(&*key, "sslmode" | "ssl-mode"))
    {
        return Err(report!(
            "The selected database secret contains unsupported connection parameters."
        ));
    }

    // SQLx appends PGOPTIONS and provides no way to unset client credentials.
    // Refuse those defaults before constructing options. Override its other PG defaults below.
    for name in UNSUPPORTED_PG_ENV {
        if std::env::var_os(name).is_some() {
            return Err(report!(
                "Unset {name} before connecting to the selected database."
            ));
        }
    }

    let username = urlencoding::decode(url.username())?;
    let password = urlencoding::decode(password)?;
    let database = urlencoding::decode(database)?;
    Ok(PgConnectOptions::new_without_pgpass()
        .host(host)
        .port(url.port().unwrap_or(5432))
        .username(&username)
        .password(&password)
        .database(&database)
        .ssl_mode(PgSslMode::VerifyFull)
        .ssl_root_cert_from_pem(RDS_CA.to_vec())
        .application_name("ai-billing"))
}
