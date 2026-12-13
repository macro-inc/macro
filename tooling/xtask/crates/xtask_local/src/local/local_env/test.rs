use super::*;
use crate::local::Mode;
use crate::local::instance::{Instance, Port};

/// The merged env a `--no-doppler` stack sees: boot stubs below, the
/// authoritative local env on top (mirrors `env_layer::resolve`).
fn local_env() -> BTreeMap<String, String> {
    let instance = Instance::derive(None, None).expect("default instance derives");
    let local = LocalEnv::for_instance(Mode::Local, &instance, true, Tunnels::default()).unwrap();
    let mut env = local.boot_stub_env();
    env.extend(local.to_env());
    env
}

#[test]
fn local_macro_api_tokens_can_be_signed_and_verified() {
    use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, Validation};
    use std::time::{SystemTime, UNIX_EPOCH};

    let env = local_env();
    let claims = serde_json::json!({
        "iss": env["MACRO_API_TOKEN_ISSUER"],
        "exp": SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() + 60,
        "macro_user_id": "macro|local@example.test",
    });
    let mut header = Header::new(Algorithm::RS256);
    header.kid = Some("macro".into());
    let token = jsonwebtoken::encode(
        &header,
        &claims,
        &EncodingKey::from_rsa_pem(env["MACRO_API_TOKEN_PRIVATE_SECRET_KEY"].as_bytes()).unwrap(),
    )
    .unwrap();
    let mut validation = Validation::new(Algorithm::RS256);
    validation.set_issuer(&[&env["MACRO_API_TOKEN_ISSUER"]]);
    let decoded = jsonwebtoken::decode::<serde_json::Value>(
        &token,
        &DecodingKey::from_rsa_pem(env["MACRO_API_TOKEN_PUBLIC_KEY"].as_bytes()).unwrap(),
        &validation,
    )
    .unwrap();
    assert_eq!(decoded.claims, claims);
}

/// Every key a local service relies on must be present — this is the test that
/// replaces "someone remembers to update defaults.env".
#[test]
fn slack_import_worker_uses_local_resources_and_starts_paused() {
    let env = local_env();
    assert_eq!(
        env["OVERRIDE_SLACK_IMPORT_QUEUE"],
        resources::queue_url(macro_queues::SlackImportQueue::LOCAL)
    );
    assert_eq!(
        env["OVERRIDE_SLACK_IMPORT_DLQ"],
        resources::queue_url(macro_queues::SlackImportDlq::LOCAL)
    );
    assert_eq!(env["UPLOAD_STAGING_BUCKET"], "bulk-upload-staging");
    assert_eq!(
        env["OVERRIDE_SEARCH_PROCESSING_SERVICE_RPC_URL"],
        "https://search-processing-service:8446"
    );
    assert_eq!(
        env["OVERRIDE_CONNECTION_GATEWAY_URL"],
        "http://connection-gateway:8080"
    );
    assert_eq!(env["INTERNAL_API_KEY"], env["INTERNAL_API_SECRET_KEY"]);
    assert_eq!(env["SLACK_IMPORT_ENABLED"], "false");
    assert_eq!(env["SLACK_IMPORT_CONCURRENCY"], "1");
}

#[test]
fn nango_is_off_by_default() {
    let env = local_env();

    assert!(!env.contains_key("NANGO_SECRET_KEY"));
}

#[test]
fn composio_is_off_by_default() {
    let env = local_env();

    assert!(!env.contains_key("COMPOSIO_API_KEY"));
}

#[test]
fn emits_required_keys() {
    let env = local_env();
    for key in [
        "ENVIRONMENT",
        "PORT",
        "FRONTEND_PORT",
        "FRONTEND_ORIGIN",
        "BASE_URL",
        "DATABASE_URL",
        "DATABASE_URL_READONLY",
        "REDIS_URI",
        "OPENSEARCH_URL",
        "LOCAL_AWS_URL",
        "LOCAL_AWS_PUBLIC_URL",
        "AWS_ACCESS_KEY_ID",
        "STATIC_STORAGE_BUCKET",
        "CONNECTION_GATEWAY_TABLE",
        "NOTIFICATION_INGRESS_QUEUE",
        "SMTP_HOST",
        "INTERNAL_API_SECRET_KEY",
        "FUSIONAUTH_API_KEY_SECRET_KEY",
        "FUSIONAUTH_PUBLIC_URL",
        "FUSIONAUTH_OAUTH_REDIRECT_URI",
        "OVERRIDE_COGNITION_PUBLIC_URL",
        "JWT_SECRET_KEY",
        // Boot-blocking stubs — service config loaders require these even in a
        // no-doppler stack (see `BootStubEnv`).
        "POSTHOG_API_KEY",
        "POSTHOG_FEATURE_FLAGS_SECURE_API_KEY",
        "REDIS_HOST",
        "MACRO_DB_URL",
        "INTERNAL_API_KEY",
        "PIPEDREAM_CLIENT_ID",
        "PIPEDREAM_CLIENT_SECRET",
        "PIPEDREAM_PROJECT_ID",
        "AUTHENTICATION_SERVICE_SECRET_KEY",
        "OPENSEARCH_USERNAME",
        "OPENSEARCH_PASSWORD",
        "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_DISTRIBUTION_URL",
        "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PUBLIC_KEY_ID",
        "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY",
        "DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY_SECRET_NAME",
        "GOOGLE_CLIENT_ID",
        "GOOGLE_CLIENT_SECRET_KEY",
        "GITHUB_CLIENT_ID",
        "GITHUB_CLIENT_SECRET",
        "GITHUB_IDP_ID",
        "ACCOUNT_LINK_STATE_SECRET",
        "STRIPE_SECRET_KEY",
        "STRIPE_PRICE_ID",
        "STRIPE_WEBHOOK_SECRET_KEY",
        "MACRO_API_TOKEN_ISSUER",
        "MACRO_API_TOKEN_PUBLIC_KEY",
        "MACRO_API_TOKEN_PRIVATE_SECRET_KEY",
        "MACRO_API_TOKEN_EXPIRY_SECONDS",
        "GMAIL_GCP_QUEUE",
        "EMAIL_SERVICE_CLOUDFRONT_SIGNER_PRIVATE_KEY",
        "EMAIL_SERVICE_CLOUDFRONT_SIGNER_PUBLIC_KEY_ID",
        "APPLE_BUNDLE_ID",
        "SNS_APNS_PLATFORM_ARN",
        "SNS_FCM_PLATFORM_ARN",
        "MCP_CREDENTIALS_KEY_SECRET_NAME",
        "ANTHROPIC_API_KEY",
        "OPENAI_DOMAIN_VERIFICATION_TOKEN",
        "GITHUB_SYNC_APP_URL",
        "GITHUB_SYNC_APP_CLIENT_ID",
        "GITHUB_SYNC_APP_CLIENT_SECRET",
        "GITHUB_INSTALLATION_STATE_SECRET",
        "GITHUB_WEBHOOK_SECRET_KEY",
        "GITHUB_SYNC_APP_PEM_SECRET_KEY",
        "LIVEKIT_SERVER_URL",
        "LIVEKIT_API_KEY",
        "LIVEKIT_API_SECRET",
        "OPENAI_API_KEY",
        "FIREWORK_API_KEY",
        "CEREBRAS_API_KEY",
        "GOOGLE_GENERATIVE_AI_API_KEY",
        "COHERE_API_KEY",
        "CAL_WEBHOOK_SECRET_KEY",
        "CAL_EVENT_TYPE_CONTENT_NAMES_KEY",
        "META_PIXEL_ID",
        "META_ACCESS_TOKEN",
        "DEV_DANGEROUS_LOCAL_CONTAINERS",
        "LOCAL_CONTAINER_IMAGE",
        "LOCAL_CONTAINER_NETWORK",
        "DAYTONA_API_KEY",
        "HARNESS_BOT_ID",
        "REPO_STORAGE_ROOT",
        "MAX_REPO_SIZE_BYTES",
        "PUSHES_PER_MINUTE",
        "TEAMMATES_OPERATOR_KEY",
    ] {
        assert!(
            env.contains_key(key),
            "missing required local env key: {key}"
        );
    }
}

/// Boot stubs are a fallback layer BELOW Doppler; `to_env` is authoritative
/// ABOVE Doppler. A key present in both would make its precedence ambiguous —
/// whichever map wrote last would silently win.
#[test]
fn boot_stubs_do_not_overlap_authoritative_env() {
    let instance = Instance::derive(None, None).expect("default instance derives");
    let local = LocalEnv::for_instance(Mode::Local, &instance, true, Tunnels::default()).unwrap();
    let authoritative = local.to_env();
    for key in local.boot_stub_env().keys() {
        assert!(
            !authoritative.contains_key(key),
            "{key} is in both boot_stub_env and to_env"
        );
    }
}

/// The boot stubs must be local-only values: the same in-network endpoints the
/// rest of the env uses, dummy creds, and never a real secret or deployed URL.
#[test]
fn boot_stubs_are_local_only() {
    let env = local_env();
    assert_eq!(
        env.get("REDIS_HOST").map(String::as_str),
        Some("redis://redis:6379")
    );
    assert_eq!(
        env.get("MACRO_DB_URL").map(String::as_str),
        Some("postgres://user:password@postgres:5432/macrodb")
    );
    // INTERNAL_API_KEY must agree with the internal-auth key other services
    // validate against, or every internal call 401s.
    assert_eq!(
        env.get("INTERNAL_API_KEY"),
        env.get("INTERNAL_API_SECRET_KEY"),
        "INTERNAL_API_KEY must match INTERNAL_API_SECRET_KEY"
    );
    assert_eq!(
        env.get("AUTHENTICATION_SERVICE_SECRET_KEY"),
        env.get("INTERNAL_API_SECRET_KEY"),
        "AUTHENTICATION_SERVICE_SECRET_KEY must match INTERNAL_API_SECRET_KEY"
    );
    assert_eq!(
        env.get("OPENSEARCH_USERNAME").map(String::as_str),
        Some("macrouser")
    );
}

/// authentication_service refuses to start unless every configured Stripe
/// price id has this shape
/// (`services/authentication_service/src/config.rs::configured_price_id`).
#[test]
fn stripe_price_id_stubs_pass_the_auth_service_check() {
    for (key, value) in local_env()
        .iter()
        .filter(|(key, _)| key.starts_with("STRIPE_") && key.ends_with("PRICE_ID"))
    {
        assert!(
            lazy_regex::regex_is_match!(r"^price_[A-Za-z0-9_]{1,64}$", value),
            "{key}={value:?} would stop authentication_service at boot"
        );
    }
}

#[test]
fn internal_auth_values_are_authoritative_local_env() {
    let env = LocalEnv::for_instance(
        Mode::Local,
        &Instance::derive(None, None).unwrap(),
        true,
        Tunnels::default(),
    )
    .unwrap()
    .to_env();
    let expected = env.get("INTERNAL_API_SECRET_KEY");

    assert_eq!(env.get("INTERNAL_API_KEY"), expected);
    assert_eq!(env.get("INTERNAL_AUTH_KEY"), expected);
    assert_eq!(env.get("AUTHENTICATION_SERVICE_SECRET_KEY"), expected);
}

/// Local must never point at real dev/prod infrastructure: endpoints are docker
/// aliases / localhost, and creds are the LocalStack dummies. (Note `ISSUER` is
/// the local `local.macro.com` JWT issuer — a value, not an endpoint — so we
/// match the *deployed* markers specifically, not a bare `.macro.com`.)
#[test]
fn values_are_local_only() {
    for (key, value) in local_env() {
        for marker in ["amazonaws.com", "-dev.macro.com", ".workers.dev"] {
            assert!(
                !value.contains(marker),
                "{key} points at deployed infra ({marker}): {value}"
            );
        }
    }
}

#[test]
fn emits_webhook_fifo_queue_override_url() {
    let env = local_env();
    assert_eq!(
        env.get(macro_queues::WebhookEventQueue::OVERRIDE_ENV_VAR_NAME)
            .map(String::as_str),
        Some("http://localstack:4566/000000000000/webhook-event-queue.fifo")
    );
}

/// In-network callers must resolve these through the docker alias. The
/// `Environment::Local` defaults are host port mappings, which inside a
/// container point back at the caller itself.
#[test]
fn emits_in_network_service_url_overrides() {
    let env = local_env();
    for (key, expected) in [
        (
            "OVERRIDE_CONNECTION_GATEWAY_URL",
            "http://connection-gateway:8080",
        ),
        (
            "OVERRIDE_CONNECTION_GATEWAY_WEBSOCKET_URL",
            "ws://connection-gateway:8080",
        ),
        (
            "OVERRIDE_MCP_SERVICE_URL",
            "http://agent-harness-service:8080",
        ),
        (
            "OVERRIDE_AGENT_GIT_SERVICE_URL",
            "http://agent-harness-service:8080/agent-git",
        ),
        (
            "OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL",
            "http://document-storage-service:8080",
        ),
        (
            "OVERRIDE_EVENT_STREAM_SERVICE_URL",
            "http://event-stream-service:8080",
        ),
        (
            "OVERRIDE_DOCUMENT_STORAGE_SERVICE_RPC_URL",
            "https://document-storage-service:8447",
        ),
        (
            "OVERRIDE_DOCUMENT_COGNITION_SERVICE_URL",
            "http://agent-harness-service:8080/cognition",
        ),
        (
            "OVERRIDE_NOTIFICATION_SERVICE_URL",
            "http://notification-service:8080",
        ),
        (
            "OVERRIDE_CONTACTS_SERVICE_URL",
            "http://contacts-service:8080",
        ),
        ("OVERRIDE_UNFURL_SERVICE_URL", "http://unfurl-service:8080"),
        (
            "OVERRIDE_IMAGE_PROXY_SERVICE_URL",
            "http://image-proxy-service:8080",
        ),
        (
            "OVERRIDE_AGENT_HARNESS_SERVICE_URL",
            "http://agent-harness-service:8080",
        ),
        (
            "OVERRIDE_AUTH_SERVICE_RPC_URL",
            "https://authentication-service:8445",
        ),
        (
            "OVERRIDE_EMAIL_SERVICE_RPC_URL",
            "https://email-service:8448",
        ),
        (
            "OVERRIDE_CODE_EXECUTION_SERVICE_RPC_URL",
            "https://code-execution-service:8449",
        ),
        (
            "OVERRIDE_SCHEDULED_ACTION_SERVICE_URL",
            "http://agent-harness-service:8080/scheduled-action",
        ),
        (
            "OVERRIDE_STATIC_FILE_SERVICE_URL",
            "http://static-file-service:8080",
        ),
        (
            "OVERRIDE_LEXICAL_SERVICE_URL",
            "http://lexical-service:8096",
        ),
        (
            "OVERRIDE_STATIC_FILE_SERVICE_URL",
            "http://static-file-service:8080",
        ),
        (
            "OVERRIDE_AI_EDITING_WORKER_URL",
            "http://ai-editing-worker:8933",
        ),
        // The bucket the harness presigns bundles in, path-style, as Docker
        // computers reach LocalStack.
        (
            "OVERRIDE_TEAMMATE_RUNTIME_BUCKET_URL",
            "http://localstack:4566/local-teammate-runtime",
        ),
        // The same bucket by name, provisioned with the other buckets and
        // over whatever Doppler says.
        ("TEAMMATE_RUNTIME_BUCKET", "local-teammate-runtime"),
    ] {
        assert_eq!(env.get(key).map(String::as_str), Some(expected));
    }
}

/// Permalinks must remain loadable when the browser is on another machine,
/// including when a headless stack serves the frontend on localhost.
#[test]
fn static_file_permalinks_go_through_the_instance_proxy() {
    let env = local_env();
    let permalink_base = env
        .get("OVERRIDE_STATIC_FILE_PUBLIC_URL")
        .expect("static file permalink base");
    let instance = Instance::derive(None, None).unwrap();
    assert_eq!(
        permalink_base,
        &format!("{}/static-file", frontend::https_origin(&instance).unwrap())
    );
    assert!(permalink_base.ends_with("/static-file"), "{permalink_base}");
    assert!(!permalink_base.contains(":8100"), "{permalink_base}");
}

/// The auth service presents `SERVICE_INTERNAL_AUTH_KEY` to document storage,
/// which validates against `DOCUMENT_STORAGE_SERVICE_AUTH_KEY`. Dev/prod point
/// both at one secret; locally they must match too or every auth-service
/// internal call (starter docs seeding at signup) is a 401.
#[test]
fn auth_service_internal_key_matches_dss_auth_key() {
    let env = local_env();
    assert_eq!(
        env.get("SERVICE_INTERNAL_AUTH_KEY"),
        env.get("DOCUMENT_STORAGE_SERVICE_AUTH_KEY"),
    );
}

/// The auth service also presents `SERVICE_INTERNAL_AUTH_KEY` to the connection
/// gateway, the agent harness, and the scheduled-action service (account
/// deletion), which validate `INTERNAL_API_KEY`. Deployed environments point
/// both at one secret; locally they must match too.
#[test]
fn auth_service_internal_key_matches_the_shared_internal_key() {
    let env = local_env();
    assert_eq!(
        env.get("SERVICE_INTERNAL_AUTH_KEY"),
        env.get("INTERNAL_API_KEY"),
    );
}

#[test]
fn aws_creds_are_dummy() {
    let env = local_env();
    assert_eq!(
        env.get("AWS_ACCESS_KEY_ID").map(String::as_str),
        Some("test")
    );
    assert_eq!(
        env.get("AWS_SECRET_ACCESS_KEY").map(String::as_str),
        Some("test")
    );
}

/// Per-instance internal secrets must differ between instances (deterministic
/// but instance-scoped), while the fixed FusionAuth identity stays constant.
#[test]
fn instance_secrets_are_scoped_but_identity_is_fixed() {
    let default = Instance::derive(None, None).unwrap();
    let agent_a = Instance::derive(Some("agent-a"), None).unwrap();
    let a = LocalEnv::for_instance(Mode::Local, &default, true, Tunnels::default())
        .unwrap()
        .to_env();
    let b = LocalEnv::for_instance(Mode::Local, &agent_a, true, Tunnels::default())
        .unwrap()
        .to_env();

    assert_ne!(
        a.get("INTERNAL_CALL_SECRET"),
        b.get("INTERNAL_CALL_SECRET"),
        "per-instance secrets should differ between instances"
    );
    assert_eq!(
        a.get("FUSIONAUTH_API_KEY_SECRET_KEY"),
        b.get("FUSIONAUTH_API_KEY_SECRET_KEY"),
        "the fixed FusionAuth identity should be constant across instances"
    );
}

#[test]
fn fusionauth_public_url_uses_the_instance_host_port() {
    let default = Instance::derive(None, None).unwrap();
    let named = Instance::derive(Some("2508"), None).unwrap();
    let default_env = LocalEnv::for_instance(Mode::Local, &default, true, Tunnels::default())
        .unwrap()
        .to_env();
    let named_env = LocalEnv::for_instance(Mode::Local, &named, true, Tunnels::default())
        .unwrap()
        .to_env();
    let named_public_url = format!("http://localhost:{}", named.port(Port::FusionAuth));

    assert_eq!(
        default_env.get("FUSIONAUTH_PUBLIC_URL").map(String::as_str),
        Some("http://localhost:9011")
    );
    assert_eq!(
        named_env.get("FUSIONAUTH_PUBLIC_URL").map(String::as_str),
        Some(named_public_url.as_str())
    );
}

/// A local stack runs sandboxes on the developer's own daemon, so it needs no
/// Daytona account to exercise the sandbox path.
#[test]
fn the_agent_harness_uses_local_containers_and_wipes_daytona() {
    let env = local_env();

    assert_eq!(
        env.get("DEV_DANGEROUS_LOCAL_CONTAINERS")
            .map(String::as_str),
        Some("true")
    );
    assert_eq!(env.get("DAYTONA_API_KEY").map(String::as_str), Some(""));
    // No `GITHUB_TOKEN`: the sandbox clones through the egress proxy, which
    // holds the credential on its behalf.
    assert!(!env.contains_key("GITHUB_TOKEN"));
    // No `CURSOR_API_KEY`: `@cursor` sessions run on the key each user
    // registers in settings, so there is no deployment-wide one to stub.
    assert!(!env.contains_key("CURSOR_API_KEY"));
    assert_eq!(
        env.get("CODEX_OAUTH_KMS_KEY_ID").map(String::as_str),
        Some(resources::CODEX_OAUTH_KMS_ALIAS)
    );
}

#[test]
fn the_whatsapp_session_service_never_points_at_the_fake_server() {
    let env = local_env();
    // Tests point the client at a fake server; a local stack never does.
    assert!(!env.contains_key("OVERRIDE_WHATSAPP_WEBSOCKET_URL"));
    assert!(!env.contains_key("OVERRIDE_WHATSAPP_MEDIA_HOST"));
}

/// Sandboxes and the harness are both containers, so they reach each other on a
/// shared Compose network and never over the host's loopback. The network name
/// has to track the instance, or a named stack's sandboxes join the wrong one.
#[test]
fn local_sandboxes_join_the_instances_compose_network() {
    let named = Instance::derive(Some("2508"), None).unwrap();
    let default_env = LocalEnv::for_instance(
        Mode::Local,
        &Instance::derive(None, None).unwrap(),
        true,
        Tunnels::default(),
    )
    .unwrap()
    .to_env();
    let named_env = LocalEnv::for_instance(Mode::Local, &named, true, Tunnels::default())
        .unwrap()
        .to_env();

    assert_eq!(
        default_env
            .get("LOCAL_CONTAINER_NETWORK")
            .map(String::as_str),
        Some("macro_services")
    );
    assert_eq!(
        named_env.get("LOCAL_CONTAINER_NETWORK").map(String::as_str),
        Some(format!("{}_services", named.project_name()).as_str())
    );
    assert_eq!(
        default_env.get("LOCAL_CONTAINER_IMAGE").map(String::as_str),
        Some("macro-agent-harness:latest")
    );
}

#[test]
fn mcp_client_public_url_uses_the_proxy_cognition_route() {
    let default = Instance::derive(None, None).unwrap();
    let named = Instance::derive(Some("2508"), None).unwrap();
    let default_env = LocalEnv::for_instance(Mode::Local, &default, true, Tunnels::default())
        .unwrap()
        .to_env();
    let named_env = LocalEnv::for_instance(Mode::Local, &named, true, Tunnels::default())
        .unwrap()
        .to_env();
    let named_public_url = format!("https://localhost:{}/cognition", named.port(Port::Proxy));

    assert_eq!(
        default_env
            .get("OVERRIDE_COGNITION_PUBLIC_URL")
            .map(String::as_str),
        Some("https://localhost:8090/cognition")
    );
    assert_eq!(
        named_env
            .get("OVERRIDE_COGNITION_PUBLIC_URL")
            .map(String::as_str),
        Some(named_public_url.as_str())
    );
}

#[test]
fn frontend_origin_tracks_how_the_app_is_served() {
    for instance in [
        Instance::derive(None, None).unwrap(),
        Instance::derive(Some("remote-dev"), Some(20100)).unwrap(),
    ] {
        for static_frontend in [true, false] {
            let env =
                LocalEnv::for_instance(Mode::Local, &instance, static_frontend, Tunnels::default())
                    .unwrap()
                    .to_env();
            let origin = if static_frontend {
                proxy::url(&instance)
            } else {
                frontend::https_origin(&instance).unwrap()
            };
            for key in [
                "FRONTEND_ORIGIN",
                "PIPEDREAM_ALLOWED_ORIGINS",
                "OVERRIDE_APP_SERVICE_URL",
            ] {
                assert_eq!(env[key], origin, "{key}");
            }
            assert_eq!(
                env["OVERRIDE_COGNITION_PUBLIC_URL"],
                format!("{origin}/cognition")
            );
            assert_eq!(
                env["OVERRIDE_STATIC_FILE_PUBLIC_URL"],
                format!("{}/static-file", frontend::https_origin(&instance).unwrap())
            );
        }
    }
}

/// In-network address, not localhost: a sandbox's localhost is its own. The
/// host is hyphenated because a sandbox's git percent-encodes `_` before
/// matching `credential.<url>.helper`, so the compose service name would leave
/// the scoped helper silently unfired.
#[test]
fn the_egress_url_override_is_the_hyphenated_in_network_alias() {
    let named = Instance::derive(Some("2508"), None).unwrap();
    let named_env = LocalEnv::for_instance(Mode::Local, &named, true, Tunnels::default())
        .unwrap()
        .to_env();

    assert_eq!(
        named_env
            .get("OVERRIDE_AGENT_HARNESS_EGRESS_URL")
            .map(String::as_str),
        Some("http://agent-harness-service:8102")
    );
    assert!(!named_env.contains_key("EGRESS_BASE_URL"));
}

#[test]
fn the_mcp_service_override_is_an_in_network_base_url() {
    let env = local_env();
    assert_eq!(
        env.get("OVERRIDE_MCP_SERVICE_URL").map(String::as_str),
        Some("http://agent-harness-service:8080")
    );
    assert!(!env.contains_key("MACRO_MCP_URL"));
}

#[test]
fn the_public_tunnel_overrides_the_egress_service_url() {
    let instance = Instance::derive(Some("2508"), None).unwrap();
    let url = "https://egress-test.trycloudflare.com";
    let env = LocalEnv::for_instance(
        Mode::Local,
        &instance,
        true,
        Tunnels {
            egress: Some(url),
            ..Tunnels::default()
        },
    )
    .unwrap()
    .to_env();

    assert_eq!(
        env.get("OVERRIDE_AGENT_HARNESS_EGRESS_URL")
            .map(String::as_str),
        Some(url)
    );
    assert!(!env.contains_key("EGRESS_BASE_URL"));
}

#[test]
fn named_instance_separates_browser_and_container_aws_endpoints() {
    let instance = Instance::derive(Some("image"), None).expect("named instance derives");
    let env = LocalEnv::for_instance(Mode::Local, &instance, false, Tunnels::default())
        .unwrap()
        .to_env();
    assert_eq!(env["LOCAL_AWS_URL"], "http://localstack:4566");
    assert_eq!(
        env["LOCAL_AWS_PUBLIC_URL"],
        format!("{}/local-storage", env["FRONTEND_ORIGIN"])
    );
    assert_eq!(
        env["DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_DISTRIBUTION_URL"],
        format!("{}/local-storage/doc-storage", env["FRONTEND_ORIGIN"])
    );
    assert_eq!(
        env["OVERRIDE_DOCUMENT_CONTENT_PUBLIC_URL"],
        env["DOCUMENT_STORAGE_SERVICE_CLOUDFRONT_DISTRIBUTION_URL"]
    );
    assert_eq!(
        env["EMAIL_SERVICE_CLOUDFRONT_DISTRIBUTION_URL"],
        format!(
            "{}/local-storage/macro-email-attachments",
            env["FRONTEND_ORIGIN"]
        )
    );
}

#[test]
fn external_runtime_egress_respects_instance_host_ports_and_public_tunnels() {
    let instance = Instance::derive(Some("preview"), None).unwrap();
    let env = LocalEnv::for_instance(Mode::Local, &instance, false, Tunnels::default())
        .unwrap()
        .to_env();
    assert_eq!(
        env["EXTERNAL_EGRESS_BASE_URL"],
        format!(
            "http://localhost:{}",
            instance.port(Port::AgentHarnessEgress)
        )
    );
    assert_eq!(
        env["OVERRIDE_AGENT_HARNESS_EGRESS_URL"],
        "http://agent-harness-service:8102"
    );
    let env = LocalEnv::for_instance(
        Mode::Local,
        &instance,
        false,
        Tunnels {
            egress: Some("https://egress.example.test"),
            ..Tunnels::default()
        },
    )
    .unwrap()
    .to_env();
    assert_eq!(
        env["EXTERNAL_EGRESS_BASE_URL"],
        "https://egress.example.test"
    );
    assert_eq!(
        env["OVERRIDE_AGENT_HARNESS_EGRESS_URL"],
        "https://egress.example.test"
    );
}

#[test]
fn the_preview_ssh_proxy_host_is_empty_without_a_published_tunnel() {
    let instance = Instance::derive(Some("preview"), None).unwrap();
    let env = LocalEnv::for_instance(Mode::Local, &instance, false, Tunnels::default())
        .unwrap()
        .to_env();
    assert_eq!(env["PREVIEW_SSH_HOST"], "localhost");
    assert_eq!(env["PREVIEW_SSH_PROXY_HOST"], "");

    let env = LocalEnv::for_instance(
        Mode::Local,
        &instance,
        false,
        Tunnels {
            preview_ssh: Some("odds-and-ends.trycloudflare.com"),
            ..Tunnels::default()
        },
    )
    .unwrap()
    .to_env();
    assert_eq!(
        env["PREVIEW_SSH_PROXY_HOST"],
        "odds-and-ends.trycloudflare.com"
    );
    // The on-machine endpoint stays first; the tunnel is a fallback, not a swap.
    assert_eq!(env["PREVIEW_SSH_HOST"], "localhost");
}

#[test]
fn a_static_stack_presigns_files_for_this_machines_name() {
    let instance = Instance::derive(Some("image"), None).expect("named instance derives");
    let env = LocalEnv::for_instance(Mode::Local, &instance, true, Tunnels::default())
        .unwrap()
        .to_env();
    assert_eq!(env["FRONTEND_ORIGIN"], proxy::url(&instance));
    assert_eq!(
        env["LOCAL_AWS_PUBLIC_URL"],
        format!(
            "{}/local-storage",
            super::super::frontend::https_origin(&instance).unwrap()
        )
    );
}

/// The code execution service refuses a run whose SDK hosts differ from the
/// ones it computes (`code_execution_core::sdk_endpoints`, in its
/// `EndpointGuard`), and the harness computes them the same way. In the
/// local stack both read the shared env file, then their compose block's
/// `environment`: every variable `SdkHost::url` reads must come out the same
/// for both containers, or every local run is refused.
#[test]
fn the_code_execution_service_sees_the_harness_sdk_hosts() {
    // What `code_execution_core::SdkHost::url` and `sdk_endpoints` read.
    const SDK_HOST_VARIABLES: &[&str] = &[
        "ENVIRONMENT",
        "OVERRIDE_DOCUMENT_CONTENT_PUBLIC_URL",
        "OVERRIDE_STATIC_FILE_PUBLIC_URL",
        "OVERRIDE_AI_EDITING_WORKER_URL",
        "OVERRIDE_DOCUMENT_STORAGE_SERVICE_URL",
        "OVERRIDE_AUTH_SERVICE_URL",
        "OVERRIDE_AGENT_HARNESS_SERVICE_URL",
        "OVERRIDE_EMAIL_SERVICE_URL",
        "OVERRIDE_CALENDAR_SERVICE_URL",
        "OVERRIDE_DOCUMENT_COGNITION_SERVICE_URL",
        "OVERRIDE_NOTIFICATION_SERVICE_URL",
        "OVERRIDE_SCHEDULED_ACTION_SERVICE_URL",
        "OVERRIDE_STATIC_FILE_SERVICE_URL",
        "OVERRIDE_CONNECTION_GATEWAY_URL",
        "OVERRIDE_CONTACTS_SERVICE_URL",
        "OVERRIDE_UNFURL_SERVICE_URL",
        "OVERRIDE_APP_SERVICE_URL",
    ];
    let compose: serde_yaml::Value = serde_yaml::from_str(
        &std::fs::read_to_string(crate::local::repo_root().join("docker/docker-compose.yml"))
            .expect("compose file"),
    )
    .expect("compose yaml");
    let block = |name: &str| -> BTreeMap<String, String> {
        compose["services"][name]["environment"]
            .as_sequence()
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| entry.as_str())
                    .filter_map(|entry| entry.split_once('='))
                    .map(|(key, value)| (key.to_owned(), value.to_owned()))
                    .collect()
            })
            .unwrap_or_default()
    };
    let shared = local_env();
    let seen = |name: &str| {
        let mut env = shared.clone();
        env.extend(block(name));
        SDK_HOST_VARIABLES
            .iter()
            .map(|key| (*key, env.get(*key).cloned()))
            .collect::<Vec<_>>()
    };
    assert!(
        compose["services"]["code-execution-service"].is_mapping(),
        "the compose file has the code execution service"
    );
    assert_eq!(
        seen("code-execution-service"),
        seen("agent_harness_service")
    );
}
