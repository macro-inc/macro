use std::sync::{Arc, Mutex};

use super::*;

#[test]
fn remote_preflight_refuses_overrides_even_if_their_values_are_empty() {
    for environment in [Environment::Develop, Environment::Production] {
        assert!(
            check_process_overrides(environment, ["RUST_LOG".into(), "AWS_PROFILE".into()]).is_ok()
        );

        for key in [
            "DATABASE_URL",
            "PGHOSTADDR",
            "PGPASSWORD",
            "PGOPTIONS",
            "PGSSLKEY",
            "PGSSLCERT",
            "LOCAL_AWS_URL",
            "AWS_ENDPOINT_URL",
            "AWS_ENDPOINT_URL_SECRETS_MANAGER",
            "LOG_SENSITIVE_BODIES",
            "INTERNAL_API_SECRET_KEY",
            "OPENAI_BASE_URL",
            "OPENAI_API_BASE",
            "OPENAI_ORG_ID",
            "OPENAI_PROJECT_ID",
            LexicalServiceUrl::OVERRIDE_ENV_VAR_NAME,
            GoogleGenerativeAiApiUrl::OVERRIDE_ENV_VAR_NAME,
        ] {
            let error = check_process_overrides(environment, [key.into()])
                .expect_err("ambient configuration refused");
            assert!(error.to_string().contains(key));
        }
    }

    for key in [
        "PGOPTIONS",
        "HTTP_PROXY",
        "http_proxy",
        "ALL_PROXY",
        "all_proxy",
    ] {
        assert!(check_process_overrides(Environment::Local, [key.into()]).is_err());
    }
    assert!(
        check_process_overrides(
            Environment::Local,
            ["DATABASE_URL".into(), "LOCAL_AWS_URL".into()]
        )
        .is_ok()
    );
}

#[tokio::test]
async fn local_target_uses_fixed_endpoints_and_read_only_startup_options() {
    let target = Target::new(Environment::Local).await.expect("local target");
    let options = target
        .database_options("test", true)
        .await
        .expect("database options");
    assert_eq!(options.get_host(), "127.0.0.1");
    assert_eq!(options.get_database(), Some("macrodb"));
    assert_eq!(
        options.get_options(),
        Some("-c default_transaction_read_only=on")
    );
    assert!(matches!(options.get_ssl_mode(), PgSslMode::Disable));
    assert_eq!(
        target.lexical_url().as_str(),
        LexicalServiceUrl::local().as_str()
    );
}

#[test]
fn deployment_selects_its_own_arn_and_requires_verified_primary_tls() {
    for (env, name, other) in [
        (Environment::Develop, "macro-db-dev", "macro-db-prod"),
        (Environment::Production, "macro-db-prod", "macro-db-dev"),
    ] {
        assert_eq!(database_secret(env).expect("remote secret"), name);
        assert!(matches_secret_arn(
            &format!("{SECRET_ARN_PREFIX}{name}-abc123"),
            name
        ));
        assert!(!matches_secret_arn(
            &format!("{SECRET_ARN_PREFIX}{other}-abc123"),
            name
        ));
        assert!(!matches_secret_arn(
            &format!("arn:aws:secretsmanager:us-east-1:111122223333:secret:{name}-abc123"),
            name,
        ));
        assert!(!matches_secret_arn(
            &format!("{SECRET_ARN_PREFIX}{name}-replica-abc123"),
            name
        ));

        let host = format!("{name}.example.us-east-1.rds.amazonaws.com");
        let url = format!("postgres://user:p%40ss@{host}:5432/macrodb?sslmode=require");
        let options = remote_database_options(&url, name).expect("validated primary");
        assert_eq!(options.get_host(), host);
        assert!(matches!(options.get_ssl_mode(), PgSslMode::VerifyFull));
        assert_eq!(
            session_options(options.clone(), "preview", true).get_options(),
            Some("-c default_transaction_read_only=on")
        );
        assert!(
            session_options(options, "execute", false)
                .get_options()
                .is_none()
        );

        for bad in [
            url.replace(name, other),
            url.replace(name, &format!("{name}-read-replica")),
            url.replace("amazonaws.com", "amazonaws.com.example.org"),
            url.replace(".example.", ".cluster-example."),
            url.replace(":5432", ":6543"),
            url.replace("/macrodb", "/another-db"),
            url.replace(":p%40ss", ""),
            url.replace("sslmode=require", "sslmode=disable"),
            format!("{url}&host=127.0.0.1"),
            format!("{url}#fragment"),
            "invalid connection with p%40ss".into(),
        ] {
            let error = remote_database_options(&bad, name).expect_err("invalid database target");
            assert!(error.is::<RejectedTarget>());
            assert!(!format!("{error:#}").contains("p%40ss"));
        }
    }
}

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0
            .lock()
            .expect("capture lock")
            .extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn trace_can_only_emit_cli_events_to_diagnostics() {
    let stderr = Captured::default();
    let writer = stderr.clone();
    let subscriber = subscriber(
        "backfill_task_embeddings",
        EnvFilter::new("trace,aws_sdk_secretsmanager=trace,sqlx=trace"),
        move || writer.clone(),
    );

    tracing::subscriber::with_default(subscriber, || {
        tracing::trace!(target: "backfill_task_embeddings::outbound", "visible backfill event");
        tracing::error!(target: "aws_sdk_secretsmanager", "hidden AWS event");
        tracing::error!(target: "aws_smithy_runtime", "hidden Smithy event");
        tracing::error!(target: "http", "hidden HTTP event");
        tracing::error!(target: "sqlx::query", "hidden SQL event");
        tracing::error!(target: "backfill_task_embeddings_extra", "hidden look-alike event");
    });

    let diagnostics = stderr.0.lock().expect("capture lock");
    let text = std::str::from_utf8(&diagnostics).expect("UTF-8 diagnostics");
    assert!(text.contains("visible backfill event"));
    assert!(!text.contains("hidden"));
}
