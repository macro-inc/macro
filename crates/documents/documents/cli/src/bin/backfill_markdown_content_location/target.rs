use std::ffi::OsString;

use anyhow::{Context as _, bail, ensure};
use macro_aws_config::SdkConfig;
use macro_env::Environment;
use service_urls::{LexicalServiceUrl, SyncServiceUrl};
use sqlx::postgres::{PgConnectOptions, PgSslMode};
use url::Url;

use super::inbound::Deployment;

const RDS_CA_BUNDLE: &[u8] = include_bytes!("rds-us-east-1-bundle.pem");

pub(super) struct Target {
    pub(super) environment: Environment,
    pub(super) sync: SyncServiceUrl,
    pub(super) lexical: LexicalServiceUrl,
    pub(super) database_secret: &'static str,
    pub(super) sync_secret: &'static str,
    pub(super) lexical_secret: &'static str,
    pub(super) bucket: &'static str,
}

impl Target {
    pub(super) fn new(deployment: Deployment) -> Self {
        let (database_secret, sync_secret, lexical_secret, bucket) = match deployment {
            Deployment::Dev => (
                "macro-db-dev",
                "sync-service-key-dev",
                "document-storage-service-auth-key-dev",
                "doc-storage-dev",
            ),
            Deployment::Prod => (
                "macro-db-prod",
                "sync-service-key-prod",
                "document-storage-service-auth-key-prod",
                "macro-document-storage-prod",
            ),
        };
        let environment = deployment.into();

        Self {
            environment,
            sync: SyncServiceUrl::default_for_environment(environment),
            lexical: LexicalServiceUrl::default_for_environment(environment),
            database_secret,
            sync_secret,
            lexical_secret,
            bucket,
        }
    }

    pub(super) fn database_options(&self, secret: &str) -> anyhow::Result<PgConnectOptions> {
        // Validate the raw URL before SQLx can interpret query parameters as
        // connection overrides (for example host, socket, or port).
        let url = Url::parse(secret)
            .map_err(|_| anyhow::anyhow!("invalid database URL in selected secret"))?;
        let matches_rds_instance = url
            .host_str()
            .and_then(|host| host.strip_suffix(".us-east-1.rds.amazonaws.com"))
            .and_then(|host| host.split_once('.'))
            .is_some_and(|(instance, suffix)| {
                instance == self.database_secret
                    && !suffix.is_empty()
                    && suffix.bytes().all(|byte| byte.is_ascii_alphanumeric())
            });
        ensure!(
            matches_rds_instance
                && matches!(url.scheme(), "postgres" | "postgresql")
                && url.port().unwrap_or(5432) == 5432
                && url.path() == "/macrodb"
                && !url.username().is_empty()
                && url.password().is_some_and(|password| !password.is_empty())
                && matches!(url.query(), None | Some("sslmode=require"))
                && url.fragment().is_none(),
            "database secret does not match the selected {} RDS target",
            self.environment,
        );

        let options = secret
            .parse::<PgConnectOptions>()
            .map_err(|_| anyhow::anyhow!("invalid PostgreSQL options in selected secret"))?;
        Ok(options
            .ssl_mode(PgSslMode::VerifyFull)
            .ssl_root_cert_from_pem(RDS_CA_BUNDLE.to_vec()))
    }
}

pub(super) fn check_process_overrides(
    keys: impl IntoIterator<Item = OsString>,
) -> anyhow::Result<()> {
    for key in keys {
        let key = key.to_string_lossy();
        if key.starts_with("PG")
            || key.starts_with("AWS_ENDPOINT_URL")
            || matches!(
                key.as_ref(),
                "LOG_SENSITIVE_BODIES"
                    | "DATABASE_URL"
                    | "LOCAL_AWS_URL"
                    | "DOCUMENT_STORAGE_BUCKET"
                    | "SYNC_SERVICE_AUTH_KEY"
                    | "INTERNAL_API_SECRET_KEY"
                    | SyncServiceUrl::OVERRIDE_ENV_VAR_NAME
                    | LexicalServiceUrl::OVERRIDE_ENV_VAR_NAME
            )
        {
            bail!("unset {key} to use the selected deployment's configuration");
        }
    }

    Ok(())
}

pub(super) async fn aws_config() -> anyhow::Result<Option<SdkConfig>> {
    let config = macro_aws_config::get_macro_aws_config().await;
    if config.endpoint_url().is_some() {
        return Ok(None);
    }

    // Share the standard operator credential chain. Leave service-specific
    // profile settings out so they cannot replace an AWS endpoint.
    let scoped = SdkConfig::builder()
        .region(config.region().cloned())
        .behavior_version(
            config
                .behavior_version()
                .context("missing AWS behavior version")?,
        )
        .credentials_provider(
            config
                .credentials_provider()
                .context("missing AWS credentials provider")?,
        )
        .build();
    Ok(Some(scoped))
}

pub(super) async fn secret(
    client: &aws_sdk_secretsmanager::Client,
    name: &'static str,
) -> anyhow::Result<String> {
    let response = client
        .get_secret_value()
        .secret_id(name)
        .send()
        .await
        .map_err(|_| anyhow::anyhow!("could not read {name} from Secrets Manager"))?;
    ensure!(
        response.name() == Some(name),
        "unexpected secret returned for {name}",
    );
    response
        .secret_string()
        .filter(|value| !value.is_empty())
        .map(ToOwned::to_owned)
        .with_context(|| format!("missing value for secret {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deployments_resolve_their_own_services_and_resources() {
        let dev = Target::new(Deployment::Dev);
        let prod = Target::new(Deployment::Prod);
        assert_eq!(
            dev.sync.as_str(),
            SyncServiceUrl::default_for_environment(Environment::Develop).as_str()
        );
        assert_eq!(
            dev.lexical.as_str(),
            LexicalServiceUrl::default_for_environment(Environment::Develop).as_str()
        );
        assert_eq!(
            prod.sync.as_str(),
            SyncServiceUrl::default_for_environment(Environment::Production).as_str()
        );
        assert_eq!(
            prod.lexical.as_str(),
            LexicalServiceUrl::default_for_environment(Environment::Production).as_str()
        );
        assert_eq!(dev.database_secret, "macro-db-dev");
        assert_eq!(prod.database_secret, "macro-db-prod");
        assert_eq!(dev.sync_secret, "sync-service-key-dev");
        assert_eq!(prod.sync_secret, "sync-service-key-prod");
        assert_eq!(dev.lexical_secret, "document-storage-service-auth-key-dev");
        assert_eq!(
            prod.lexical_secret,
            "document-storage-service-auth-key-prod"
        );
        assert_eq!(dev.bucket, "doc-storage-dev");
        assert_eq!(prod.bucket, "macro-document-storage-prod");
    }

    #[test]
    fn refuses_cross_environment_database_and_url_redirects() {
        let target = Target::new(Deployment::Dev);
        let host = "macro-db-dev.example.us-east-1.rds.amazonaws.com";
        let url = format!("postgres://user:placeholder@{host}:5432/macrodb");
        let options = target
            .database_options(&url)
            .expect("dev RDS connection options");
        assert_eq!(
            options.get_host(),
            "macro-db-dev.example.us-east-1.rds.amazonaws.com"
        );
        assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));

        for url in [
            url.replace("macro-db-dev", "macro-db-prod"),
            url.replace("macro-db-dev", "macro-db-dev-read-replica"),
            url.replace("amazonaws.com", "amazonaws.com.example.org"),
            "invalid:placeholder".to_owned(),
            url.replace(":5432", ":6432"),
            url.replace("/macrodb", "/another-db"),
            url.replace(":placeholder", ""),
            format!("{url}?host=other"),
            format!("{url}?sslmode=disable"),
        ] {
            let error = target.database_options(&url).expect_err("invalid target");
            assert!(!error.to_string().contains("placeholder"));
        }
    }

    #[test]
    fn refuses_ambient_target_and_credential_overrides() {
        assert!(check_process_overrides(["RUST_LOG".into(), "ENVIRONMENT".into()]).is_ok());
        for key in [
            "DATABASE_URL",
            "PGHOSTADDR",
            "PGPASSWORD",
            "PGOPTIONS",
            "PGSSLKEY",
            "PGSSLCERT",
            "LOG_SENSITIVE_BODIES",
            "AWS_ENDPOINT_URL",
            "AWS_ENDPOINT_URL_S3",
            "LOCAL_AWS_URL",
            "DOCUMENT_STORAGE_BUCKET",
            "SYNC_SERVICE_AUTH_KEY",
            "INTERNAL_API_SECRET_KEY",
            SyncServiceUrl::OVERRIDE_ENV_VAR_NAME,
            LexicalServiceUrl::OVERRIDE_ENV_VAR_NAME,
        ] {
            let error = check_process_overrides([key.into()]).expect_err("override refused");
            assert!(error.to_string().contains(key));
        }
    }
}
