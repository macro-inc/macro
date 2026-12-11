use super::*;
use crate::openbao::signer::LocalJwtSigner;
use axum::{
    Router,
    body::Bytes,
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::any,
};
use p256::pkcs8::EncodePublicKey;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

const ISSUER: &str = "macro-local-passwords";

/// A fixed P-256 key standing in for the KMS key.
fn signing_key() -> p256::ecdsa::SigningKey {
    p256::ecdsa::SigningKey::from_bytes(&[7u8; 32].into()).expect("fixed P-256 scalar")
}

/// An in-memory OpenBao for the paths setup reads and writes. Like OpenBao
/// 2.7.2 policy matching, it refuses a JSON number in any write.
#[derive(Default)]
struct Vault {
    /// Namespace path to its `tainted` flag.
    namespaces: HashMap<String, bool>,
    /// `(namespace, mounts|auth, path/)` to `{type, options}`.
    mounts: HashMap<(String, &'static str, String), Value>,
    /// `(namespace or "", path)` to the stored `data`.
    store: HashMap<(String, String), Value>,
    /// Every write as `(namespace or "", path)`, in order.
    writes: Vec<(String, String)>,
    /// The login JWTs presented.
    logins: Vec<String>,
    /// Answer login with this instead, as an unbootstrapped provisioner mount does.
    deny_login: Option<(StatusCode, &'static str)>,
    /// Reject authenticated calls presenting this token (simulating expiry/revocation).
    reject_token: Option<String>,
    /// Reject every authenticated call with 403 (simulating a policy denial).
    deny_all_calls: bool,
    /// Another caller creates the namespace while this one POSTs: OpenBao reads
    /// it as tainted once, then ready.
    racing_namespace: bool,
    /// Another caller enables the `passwords` mount first.
    racing_mount: bool,
    /// The first policy write commits but answers 500.
    failing_policy_commit: bool,
}

fn errors(status: StatusCode, message: &str) -> Response {
    (status, axum::Json(json!({ "errors": [message] }))).into_response()
}

fn data(value: Value) -> Response {
    axum::Json(json!({ "data": value })).into_response()
}

fn has_number(value: &Value) -> bool {
    match value {
        Value::Number(_) => true,
        Value::Array(values) => values.iter().any(has_number),
        Value::Object(values) => values.values().any(has_number),
        _ => false,
    }
}

/// OpenBao stores durations and leeways as seconds and reads them back as numbers.
fn stored_role(body: Value) -> Value {
    let mut role = body.as_object().expect("role object").clone();
    for (name, value) in role.iter_mut() {
        let Some(text) = value.as_str() else { continue };
        if name.ends_with("_leeway") {
            *value = json!(text.parse::<i64>().expect("leeway"));
        } else if name.ends_with("_ttl") {
            *value = json!(text.trim_end_matches('s').parse::<i64>().expect("ttl"));
        }
    }
    role.insert("token_period".into(), json!(0));
    role.insert("token_num_uses".into(), json!(0));
    role.insert("token_bound_cidrs".into(), json!([]));
    Value::Object(role)
}

async fn route(
    State(vault): State<Arc<Mutex<Vault>>>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let mut vault = vault.lock().expect("vault");
    let path = uri.path().trim_start_matches("/v1/").to_owned();
    let namespace = headers
        .get("X-Vault-Namespace")
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    let body: Value = serde_json::from_slice(&body).unwrap_or(Value::Null);

    if path == "auth/macro-provisioner/login" {
        if let Some((status, message)) = vault.deny_login {
            return errors(status, message);
        }
        vault
            .logins
            .push(body["jwt"].as_str().expect("jwt").to_owned());
        let token = format!("synthetic-provisioner-{}", vault.logins.len());
        return axum::Json(json!({"auth":{"client_token":token,"lease_duration":60}}))
            .into_response();
    }
    let token = headers
        .get("X-Vault-Token")
        .expect("token")
        .to_str()
        .expect("utf8 token");
    assert!(
        token.starts_with("synthetic-provisioner-"),
        "unexpected token {token}"
    );
    if vault.deny_all_calls || vault.reject_token.as_deref() == Some(token) {
        return errors(StatusCode::FORBIDDEN, "permission denied");
    }
    if !namespace.is_empty() && !vault.namespaces.contains_key(&namespace) {
        return errors(StatusCode::NOT_FOUND, "namespace not found");
    }

    if method == Method::GET {
        if path == "sys/audit" {
            return data(json!({"passwords/":{"type":"file","options":{"log_raw":"false"}}}));
        }
        if let Some(child) = path.strip_prefix("sys/namespaces/") {
            let Some(tainted) = vault.namespaces.get(child).copied() else {
                return errors(StatusCode::NOT_FOUND, "");
            };
            // A racing creation settles after one read.
            vault.namespaces.insert(child.to_owned(), false);
            return data(json!({"id":"synthetic","path":format!("{child}/"),"tainted":tainted}));
        }
        if path == "sys/mounts" || path == "sys/auth" {
            let kind = if path == "sys/mounts" {
                "mounts"
            } else {
                "auth"
            };
            let listed: serde_json::Map<String, Value> = vault
                .mounts
                .iter()
                .filter(|((each, each_kind, _), _)| *each == namespace && *each_kind == kind)
                .map(|((_, _, name), mount)| (name.clone(), mount.clone()))
                .collect();
            return data(Value::Object(listed));
        }
        if path == "passwords/config" {
            let config = vault
                .store
                .get(&(namespace, path))
                .cloned()
                .unwrap_or(json!({"max_versions":0,"cas_required":false}));
            return data(config);
        }
        return match vault.store.get(&(namespace, path)) {
            Some(found) => data(found.clone()),
            None => errors(StatusCode::NOT_FOUND, ""),
        };
    }

    if has_number(&body) {
        return errors(StatusCode::FORBIDDEN, "permission denied");
    }
    vault.writes.push((namespace.clone(), path.clone()));
    if let Some(child) = path.strip_prefix("sys/namespaces/") {
        if vault.racing_namespace {
            vault.racing_namespace = false;
            vault.namespaces.insert(child.to_owned(), true);
            return errors(
                StatusCode::BAD_REQUEST,
                "namespace is being created or deleted",
            );
        }
        vault.namespaces.insert(child.to_owned(), false);
        return data(json!({"id":"synthetic","path":format!("{child}/"),"tainted":false}));
    }
    for (prefix, kind) in [("sys/mounts/", "mounts"), ("sys/auth/", "auth")] {
        if let Some(name) = path.strip_prefix(prefix) {
            let key = (namespace.clone(), kind, format!("{name}/"));
            let mount = json!({"type": body["type"], "options": body.get("options")});
            if vault.racing_mount && name == "passwords" {
                vault.racing_mount = false;
                vault.mounts.insert(key, mount);
                return errors(
                    StatusCode::BAD_REQUEST,
                    "path is already in use at passwords/",
                );
            }
            if vault.mounts.contains_key(&key) {
                return errors(StatusCode::BAD_REQUEST, "path is already in use");
            }
            vault.mounts.insert(key, mount);
            return StatusCode::NO_CONTENT.into_response();
        }
    }
    let stored = if path == "passwords/config" {
        json!({
            "max_versions": body["max_versions"].as_str().expect("string").parse::<u64>().expect("number"),
            "cas_required": body["cas_required"],
        })
    } else if path.contains("/role/") {
        stored_role(body)
    } else if path == "auth/macro/config" {
        // OpenBao returns stored PEMs without their trailing newline.
        let mut config = body;
        config["oidc_discovery_url"] = json!("");
        config["jwks_url"] = json!("");
        config
    } else {
        body
    };
    vault.store.insert((namespace, path.clone()), stored);
    if path.starts_with("sys/policies/acl/") && vault.failing_policy_commit {
        vault.failing_policy_commit = false;
        return errors(
            StatusCode::INTERNAL_SERVER_ERROR,
            "transaction commit failed",
        );
    }
    StatusCode::NO_CONTENT.into_response()
}

async fn fake_openbao(
    vault: Vault,
) -> (
    OpenBaoVaultSetup,
    Arc<Mutex<Vault>>,
    p256::ecdsa::SigningKey,
    tokio::task::JoinHandle<()>,
) {
    let vault = Arc::new(Mutex::new(vault));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("listener");
    let address = listener.local_addr().expect("address");
    let state = vault.clone();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().fallback(any(route)).with_state(state),
        )
        .await
        .expect("server")
    });
    let key = signing_key();
    let signer = Arc::new(LoginSigner::new(
        ISSUER.into(),
        Arc::new(LocalJwtSigner::new(key.clone())),
    ));
    let setup = OpenBaoVaultSetup::new(format!("http://{address}"), signer).expect("setup");
    (setup, vault, key, server)
}

fn writes(vault: &Mutex<Vault>) -> Vec<(String, String)> {
    std::mem::take(&mut vault.lock().expect("vault").writes)
}

#[tokio::test]
async fn fresh_team_creates_every_piece_lifecycle_role_first() {
    let (setup, vault, key, server) = fake_openbao(Vault::default()).await;
    let team = TeamId(uuid::Uuid::now_v7());
    let namespace = format!("team-{}", team.0);

    let created = setup
        .run(team, Instant::now() + Duration::from_secs(8))
        .await;

    server.abort();
    assert_eq!(
        created.expect("provisioned"),
        vec![
            Piece::LifecycleRole,
            Piece::Namespace,
            Piece::PasswordsMount,
            Piece::TotpMount,
            Piece::KvConfig,
            Piece::AuthMount,
            Piece::JwtConfig,
            Piece::ServicePolicy,
            Piece::ServiceRole,
        ]
    );
    let vault = vault.lock().expect("vault");
    assert_eq!(
        vault.writes,
        vec![
            (
                String::new(),
                format!("auth/macro-lifecycle/role/{namespace}")
            ),
            (String::new(), format!("sys/namespaces/{namespace}")),
            (namespace.clone(), "sys/mounts/passwords".into()),
            (namespace.clone(), "sys/mounts/totp".into()),
            (namespace.clone(), "passwords/config".into()),
            (namespace.clone(), "sys/auth/macro".into()),
            (namespace.clone(), "auth/macro/config".into()),
            (
                namespace.clone(),
                "sys/policies/acl/passwords-service".into()
            ),
            (
                namespace.clone(),
                "auth/macro/role/passwords-service".into()
            ),
        ]
    );
    let public_key = key
        .verifying_key()
        .to_public_key_pem(p256::pkcs8::LineEnding::LF)
        .expect("public key PEM");
    let public_key = public_key.trim();
    assert!(public_key.starts_with("-----BEGIN PUBLIC KEY-----\n"));
    assert_eq!(
        vault.store[&(namespace.clone(), "auth/macro/config".to_owned())]["jwt_validation_pubkeys"],
        json!([public_key])
    );
    assert_eq!(
        vault.store[&(
            namespace.clone(),
            "auth/macro/role/passwords-service".to_owned()
        )]["bound_claims"],
        json!({"team_id": team.0.to_string()})
    );
    assert_eq!(
        vault.store[&(
            String::new(),
            format!("auth/macro-lifecycle/role/{namespace}")
        )]["user_claim"],
        json!("team_id")
    );

    // The login JWT verifies against the public key the team's config pins.
    assert_eq!(
        vault.store[&(namespace.clone(), "auth/macro/config".to_owned())]["jwt_supported_algs"],
        json!(["ES256"])
    );
    let mut validation = jsonwebtoken::Validation::new(jsonwebtoken::Algorithm::ES256);
    validation.set_audience(&["macro-openbao-provisioner"]);
    validation.set_issuer(&[ISSUER]);
    validation.leeway = 0;
    let claims = jsonwebtoken::decode::<Value>(
        &vault.logins[0],
        &jsonwebtoken::DecodingKey::from_ec_pem(public_key.as_bytes()).expect("decoding key"),
        &validation,
    )
    .expect("provisioner JWT")
    .claims;
    assert_eq!(claims["sub"], "macro-openbao-provisioner");
    assert_eq!(
        claims["exp"].as_i64().expect("exp") - claims["iat"].as_i64().expect("iat"),
        60
    );
    assert!(claims.get("team_id").is_none());
}

#[tokio::test]
async fn healthy_vault_gets_no_writes() {
    let (setup, vault, _, server) = fake_openbao(Vault::default()).await;
    let team = TeamId(uuid::Uuid::now_v7());
    setup
        .provision(team, Duration::from_secs(8))
        .await
        .expect("first setup");
    writes(&vault);

    let again = setup.provision(team, Duration::from_secs(8)).await;

    server.abort();
    assert_eq!(again, Ok(Provisioned { created: false }));
    assert_eq!(writes(&vault), vec![]);
}

#[tokio::test]
async fn one_missing_piece_is_the_only_write() {
    let (setup, vault, _, server) = fake_openbao(Vault::default()).await;
    let team = TeamId(uuid::Uuid::now_v7());
    let namespace = format!("team-{}", team.0);
    setup
        .provision(team, Duration::from_secs(8))
        .await
        .expect("first setup");
    writes(&vault);
    vault.lock().expect("vault").store.remove(&(
        namespace.clone(),
        "sys/policies/acl/passwords-service".to_owned(),
    ));

    let created = setup
        .run(team, Instant::now() + Duration::from_secs(8))
        .await;

    server.abort();
    assert_eq!(created.expect("resumed"), vec![Piece::ServicePolicy]);
    assert_eq!(
        writes(&vault),
        vec![(namespace, "sys/policies/acl/passwords-service".to_owned())]
    );
}

#[tokio::test]
async fn differing_piece_is_incompatible_and_nothing_is_written() {
    for (piece, path, field, value) in [
        (
            Piece::ServiceRole,
            "auth/macro/role/passwords-service",
            "bound_audiences",
            json!(["someone-else"]),
        ),
        (
            Piece::JwtConfig,
            "auth/macro/config",
            "bound_issuer",
            json!("someone-else"),
        ),
        (
            Piece::ServicePolicy,
            "sys/policies/acl/passwords-service",
            "policy",
            json!("path \"*\" { capabilities = [\"read\"] }"),
        ),
    ] {
        let (setup, vault, _, server) = fake_openbao(Vault::default()).await;
        let team = TeamId(uuid::Uuid::now_v7());
        let namespace = format!("team-{}", team.0);
        setup
            .provision(team, Duration::from_secs(8))
            .await
            .expect("first setup");
        writes(&vault);
        vault
            .lock()
            .expect("vault")
            .store
            .get_mut(&(namespace, path.to_owned()))
            .expect("stored piece")[field] = value;

        let run = setup
            .run(team, Instant::now() + Duration::from_secs(8))
            .await;
        let provision = setup.provision(team, Duration::from_secs(8)).await;

        server.abort();
        assert!(
            matches!(run, Err(Failure::Incompatible(found)) if found == piece),
            "{piece:?}"
        );
        assert_eq!(provision, Err(SetupError::Incompatible));
        assert_eq!(writes(&vault), vec![], "{piece:?}");
    }
}

#[tokio::test]
async fn a_team_set_up_by_the_earlier_per_team_script_is_ready_without_writes() {
    let (setup, vault, _, server) = fake_openbao(Vault::default()).await;
    let team = TeamId(uuid::Uuid::now_v7());
    let namespace = format!("team-{}", team.0);
    setup
        .provision(team, Duration::from_secs(8))
        .await
        .expect("first setup");
    writes(&vault);
    // The earlier script's lifecycle role: `user_claim=sub` and its own policy.
    {
        let mut vault = vault.lock().expect("vault");
        let role = vault
            .store
            .get_mut(&(
                String::new(),
                format!("auth/macro-lifecycle/role/{namespace}"),
            ))
            .expect("lifecycle role");
        role["user_claim"] = json!("sub");
        role["token_policies"] = json!([format!("passwords-lifecycle-{}", team.0)]);
    }

    let created = setup
        .run(team, Instant::now() + Duration::from_secs(8))
        .await;

    server.abort();
    assert_eq!(created.expect("ready"), vec![]);
    assert_eq!(writes(&vault), vec![]);
}

#[tokio::test]
async fn a_kv_v1_mount_is_incompatible() {
    let (setup, vault, _, server) = fake_openbao(Vault::default()).await;
    let team = TeamId(uuid::Uuid::now_v7());
    let namespace = format!("team-{}", team.0);
    {
        let mut vault = vault.lock().expect("vault");
        vault.namespaces.insert(namespace.clone(), false);
        vault.mounts.insert(
            (namespace, "mounts", "passwords/".to_owned()),
            json!({"type":"kv","options":{"version":"1"}}),
        );
    }

    let run = setup
        .run(team, Instant::now() + Duration::from_secs(8))
        .await;

    server.abort();
    assert!(matches!(
        run,
        Err(Failure::Incompatible(Piece::PasswordsMount))
    ));
    // Only the lifecycle role, which every existing namespace needs to be erasable.
    assert_eq!(writes(&vault).len(), 1);
}

#[tokio::test]
async fn concurrent_creators_converge_on_one_namespace() {
    let (setup, vault, _, server) = fake_openbao(Vault {
        racing_namespace: true,
        racing_mount: true,
        failing_policy_commit: true,
        ..Vault::default()
    })
    .await;
    let team = TeamId(uuid::Uuid::now_v7());
    let namespace = format!("team-{}", team.0);

    let created = setup
        .run(team, Instant::now() + Duration::from_secs(8))
        .await;

    server.abort();
    let created = created.expect("provisioned");
    // The other caller created the namespace and the passwords mount, and the
    // policy write that answered 500 had committed.
    assert!(!created.contains(&Piece::Namespace));
    assert!(!created.contains(&Piece::PasswordsMount));
    assert!(!created.contains(&Piece::ServicePolicy));
    assert!(created.contains(&Piece::TotpMount));
    let writes = writes(&vault);
    assert_eq!(
        writes
            .iter()
            .filter(|(_, path)| *path == format!("sys/namespaces/{namespace}"))
            .count(),
        1
    );
    assert_eq!(
        writes
            .iter()
            .filter(|(_, path)| path == "sys/policies/acl/passwords-service")
            .count(),
        1
    );
}

#[tokio::test]
async fn passed_deadline_stops_before_the_namespace() {
    let (setup, vault, _, server) = fake_openbao(Vault::default()).await;
    let team = TeamId(uuid::Uuid::now_v7());
    let namespace = format!("team-{}", team.0);

    let run = setup.run(team, Instant::now()).await;
    let lifecycle_only = writes(&vault);
    let provision = setup.provision(team, Duration::ZERO).await;

    server.abort();
    assert!(matches!(run, Err(Failure::DeadlineExceeded)));
    assert_eq!(
        lifecycle_only,
        vec![(
            String::new(),
            format!("auth/macro-lifecycle/role/{namespace}")
        )]
    );
    assert_eq!(provision, Err(SetupError::Unavailable));
    assert_eq!(writes(&vault), vec![]);
    assert!(vault.lock().expect("vault").namespaces.is_empty());
}

#[tokio::test]
async fn unbootstrapped_provisioner_mount_is_unavailable() {
    for denial in [
        (
            StatusCode::BAD_REQUEST,
            "role \"provisioner\" could not be found",
        ),
        (StatusCode::FORBIDDEN, "permission denied"),
    ] {
        let (setup, vault, _, server) = fake_openbao(Vault {
            deny_login: Some(denial),
            ..Vault::default()
        })
        .await;
        let team = TeamId(uuid::Uuid::now_v7());

        let provision = setup.provision(team, Duration::from_secs(8)).await;
        let exists = setup.namespace_exists(team).await;

        server.abort();
        assert_eq!(provision, Err(SetupError::Unavailable));
        assert_eq!(exists, Err(SetupError::Unavailable));
        assert_eq!(writes(&vault), vec![]);
    }
}

#[derive(Clone, Default)]
struct LogBuffer(Arc<Mutex<Vec<u8>>>);
impl std::io::Write for LogBuffer {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("log lock").extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for LogBuffer {
    type Writer = Self;
    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// Run `provision` under a capturing subscriber and return what it logged.
async fn provision_logs(setup: &OpenBaoVaultSetup) -> (Result<Provisioned, SetupError>, String) {
    use tracing::instrument::WithSubscriber;
    let buffer = LogBuffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(buffer.clone())
        .finish();
    let team = TeamId(uuid::Uuid::now_v7());
    let result = setup
        .provision(team, Duration::from_secs(8))
        .with_subscriber(subscriber)
        .await;
    let logs = String::from_utf8_lossy(&buffer.0.lock().expect("logs")).into_owned();
    (result, logs)
}

/// The failed setup span names the OpenBao call, its status and the reason
/// OpenBao gave, as a fixed category, never OpenBao's own text.
#[tokio::test]
async fn a_failed_provision_records_which_call_failed_and_why() {
    for (denial, error_type, reason) in [
        (
            (StatusCode::SERVICE_UNAVAILABLE, "Vault is sealed"),
            "unavailable",
            "sealed",
        ),
        (
            (StatusCode::FORBIDDEN, "permission denied"),
            "authentication",
            "permission_denied",
        ),
        (
            (
                StatusCode::BAD_REQUEST,
                "role \"provisioner\" could not be found",
            ),
            "authentication",
            "role_not_found",
        ),
    ] {
        let (setup, _, _, server) = fake_openbao(Vault {
            deny_login: Some(denial),
            ..Vault::default()
        })
        .await;

        let (result, logs) = provision_logs(&setup).await;

        server.abort();
        assert_eq!(result, Err(SetupError::Unavailable));
        let status = denial.0.as_u16();
        assert!(
            logs.contains(&format!(
                "team vault provisioner unavailable: openbao.login_provisioner failed: {error_type}, status {status}, {reason}"
            )),
            "{logs}"
        );
        assert!(
            logs.contains(&format!("error.type=\"{error_type}\"")),
            "{logs}"
        );
        assert!(
            logs.contains(&format!("openbao.reason=\"{reason}\"")),
            "{logs}"
        );
        assert!(
            logs.contains(&format!("http.response.status_code={status}")),
            "{logs}"
        );
        assert!(!logs.contains(denial.1), "{logs}");
    }
}

#[tokio::test]
async fn an_unreachable_vault_is_recorded_as_a_connect_failure() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("listener");
    let address = listener.local_addr().expect("address");
    drop(listener);
    let signer = Arc::new(LoginSigner::new(
        ISSUER.into(),
        Arc::new(LocalJwtSigner::new(signing_key())),
    ));
    let setup = OpenBaoVaultSetup::new(format!("http://{address}"), signer).expect("setup");

    let (result, logs) = provision_logs(&setup).await;

    assert_eq!(result, Err(SetupError::Unavailable));
    assert!(
        logs.contains("openbao.login_provisioner failed: transport, connect"),
        "{logs}"
    );
    assert!(logs.contains("openbao.reason=\"connect\""), "{logs}");
}

#[tokio::test]
async fn namespace_exists_reads_without_writing() {
    let (setup, vault, _, server) = fake_openbao(Vault::default()).await;
    let team = TeamId(uuid::Uuid::now_v7());

    let before = setup.namespace_exists(team).await;
    setup
        .provision(team, Duration::from_secs(8))
        .await
        .expect("setup");
    writes(&vault);
    let after = setup.namespace_exists(team).await;

    server.abort();
    assert_eq!(before, Ok(false));
    assert_eq!(after, Ok(true));
    assert_eq!(writes(&vault), vec![]);
    assert_eq!(vault.lock().expect("vault").logins.len(), 1);
}

#[tokio::test]
async fn provisioner_token_is_reused_refreshed_on_cached_denial_and_never_retried_when_fresh() {
    let (setup, vault, _, server) = fake_openbao(Vault::default()).await;
    let first = TeamId(uuid::Uuid::now_v7());
    let second = TeamId(uuid::Uuid::now_v7());

    // Two provisions and a namespace check reuse one login token.
    setup
        .provision(first, Duration::from_secs(8))
        .await
        .expect("first");
    setup
        .provision(second, Duration::from_secs(8))
        .await
        .expect("second");
    assert_eq!(setup.namespace_exists(first).await, Ok(true));
    assert_eq!(vault.lock().expect("vault").logins.len(), 1);

    // Revoking the cached token forces one fresh login and both provision and
    // namespace_exists recover cleanly.
    vault.lock().expect("vault").reject_token = Some("synthetic-provisioner-1".into());
    assert_eq!(setup.namespace_exists(second).await, Ok(true));
    assert_eq!(vault.lock().expect("vault").logins.len(), 2);

    vault.lock().expect("vault").reject_token = Some("synthetic-provisioner-2".into());
    let third = TeamId(uuid::Uuid::now_v7());
    setup
        .provision(third, Duration::from_secs(8))
        .await
        .expect("third after refresh");
    assert_eq!(vault.lock().expect("vault").logins.len(), 3);

    // A freshly issued token denied by policy is not retried in a loop.
    {
        let mut vault = vault.lock().expect("vault");
        vault.reject_token = None;
        vault.deny_all_calls = true;
    }
    // Cached token 3 is rejected once -> refreshes to token 4 -> fresh token 4
    // is rejected once -> fails without a 5th login.
    assert_eq!(
        setup.namespace_exists(third).await,
        Err(SetupError::Unavailable)
    );
    assert_eq!(vault.lock().expect("vault").logins.len(), 4);

    // With no cached token (`cache_hit == false`), fresh-token denial fails
    // after exactly 1 login on both `namespace_exists` and `provision`.
    setup.session.lock().await.cached = None;
    assert_eq!(
        setup.namespace_exists(third).await,
        Err(SetupError::Unavailable)
    );
    assert_eq!(vault.lock().expect("vault").logins.len(), 5);

    setup.session.lock().await.cached = None;
    assert_eq!(
        setup.provision(third, Duration::from_secs(8)).await,
        Err(SetupError::Unavailable)
    );
    assert_eq!(vault.lock().expect("vault").logins.len(), 6);

    server.abort();
}

#[tokio::test]
async fn provisioner_token_refreshes_before_lease_margin_expires() {
    let (setup, vault, _, server) = fake_openbao(Vault::default()).await;
    let team = TeamId(uuid::Uuid::now_v7());

    assert_eq!(setup.namespace_exists(team).await, Ok(false));
    assert_eq!(vault.lock().expect("vault").logins.len(), 1);

    // Force the cached token's refresh deadline into the past without sleeping.
    {
        let mut cache = setup.session.lock().await;
        cache.cached.as_mut().expect("cached session").refresh_at =
            Instant::now() - Duration::from_secs(1);
    }

    assert_eq!(setup.namespace_exists(team).await, Ok(false));
    assert_eq!(vault.lock().expect("vault").logins.len(), 2);

    server.abort();
}

#[tokio::test]
#[ignore = "requires explicit disposable local OpenBao 2.7.2 and bootstrap signing key"]
#[expect(
    clippy::disallowed_methods,
    reason = "disposable fixture requires explicit process environment and must never inherit APP_SECRETS_JSON"
)]
async fn real_vault_provisioner_sets_up_a_team_the_provider_can_use() {
    use crate::openbao::OpenBaoProvider;
    use passwords_core::{
        models::{ItemId, SecretString, SecretValues},
        ports::SecretProvider,
    };

    let address = std::env::var("PASSWORDS_TEST_OPENBAO_ADDRESS")
        .expect("explicit disposable local OpenBao address");
    let key_path = std::env::var("PASSWORDS_TEST_OPENBAO_SIGNING_KEY")
        .expect("explicit synthetic signing key file");
    let public_key_path = std::env::var("PASSWORDS_TEST_OPENBAO_PUBLIC_KEY")
        .expect("explicit synthetic public key file");
    let key = std::fs::read_to_string(key_path).expect("fixture key");
    // The local bootstrap sets up the root, with the provisioner trusting the
    // service key, and one operator-provisioned team.
    let status = std::process::Command::new("python3")
        .args([
            "../../infra/local/openbao/bootstrap.py",
            "--address",
            &address,
            "--team-id",
            &uuid::Uuid::now_v7().to_string(),
            "--jwt-public-key",
            &public_key_path,
            "--jwt-issuer",
            ISSUER,
            "--jwt-alg",
            "ES256",
            "--provisioner-public-key",
            &public_key_path,
            "--provisioner-issuer",
            ISSUER,
            "--provisioner-alg",
            "ES256",
        ])
        .status()
        .expect("local bootstrap executable");
    assert!(status.success(), "bootstrap root and provisioner identity");
    // One signer for both, as the document storage service composes them.
    let signer = Arc::new(LoginSigner::new(
        ISSUER.into(),
        Arc::new(LocalJwtSigner::from_pkcs8_pem(&key).expect("P-256 PKCS#8 signing key")),
    ));
    let setup = OpenBaoVaultSetup::new(address.clone(), signer.clone()).expect("provisioner");
    let provider = OpenBaoProvider::new(address, signer).expect("provider");
    let team = TeamId(uuid::Uuid::now_v7());

    assert_eq!(setup.namespace_exists(team).await, Ok(false));
    assert_eq!(
        setup
            .run(team, Instant::now() + Duration::from_secs(8))
            .await
            .expect("first setup")
            .len(),
        9
    );
    assert_eq!(
        setup.provision(team, Duration::from_secs(8)).await,
        Ok(Provisioned { created: false })
    );
    assert_eq!(setup.namespace_exists(team).await, Ok(true));
    let values = SecretValues {
        username: SecretString("synthetic-user".into()),
        password: SecretString("synthetic-password".into()),
        notes: SecretString(String::new()),
        fields: vec![],
    };
    let item = ItemId(uuid::Uuid::now_v7());
    assert_eq!(
        provider
            .write(team, item, 0, uuid::Uuid::now_v7(), &values)
            .await
            .expect("value write in the provisioned vault"),
        1
    );
    assert_eq!(
        setup.provision(team, Duration::from_secs(8)).await,
        Ok(Provisioned { created: false })
    );
}
