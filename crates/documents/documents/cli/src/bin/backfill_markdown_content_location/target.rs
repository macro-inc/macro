use std::ffi::OsString;

use macro_env::Environment;
use service_urls::{LexicalServiceUrl, SyncServiceUrl};

use super::inbound::Deployment;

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
}

pub(super) fn check_process_overrides(
    keys: impl IntoIterator<Item = OsString>,
) -> anyhow::Result<()> {
    macro_db_operator::check_process_overrides(
        keys,
        &[
            "DOCUMENT_STORAGE_BUCKET",
            "SYNC_SERVICE_AUTH_KEY",
            "INTERNAL_API_SECRET_KEY",
            SyncServiceUrl::OVERRIDE_ENV_VAR_NAME,
            LexicalServiceUrl::OVERRIDE_ENV_VAR_NAME,
        ],
    )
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
