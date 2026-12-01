use super::*;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, header, method, path},
};

async fn provisioner(server: &MockServer) -> (OpenBaoClient, Session) {
    Mock::given(method("POST"))
        .and(path("/v1/auth/macro-provisioner/login"))
        .and(body_json(
            serde_json::json!({"jwt":"synthetic-jwt","role":"provisioner"}),
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"auth":{"client_token":"synthetic-token","lease_duration":60}}),
        ))
        .expect(1)
        .mount(server)
        .await;
    let client = OpenBaoClient::new(&server.uri()).expect("client");
    let session = client
        .login_provisioner(
            "provisioner",
            &SecretString::new("synthetic-jwt".into()),
            Some("audit-fixture"),
        )
        .await
        .expect("login");
    (client, session)
}

fn rejected(message: &str) -> ResponseTemplate {
    ResponseTemplate::new(400).set_body_json(serde_json::json!({ "errors": [message] }))
}

#[tokio::test]
async fn provisioner_login_is_a_parent_session_that_can_address_one_child() {
    let server = MockServer::start().await;
    let (_, session) = provisioner(&server).await;
    assert_eq!(session.lease_duration(), Duration::from_secs(60));
    let child = session.in_child("team-fixture").expect("child");
    assert!(
        child.in_child("team-other").is_err(),
        "a child is not a parent"
    );
    assert!(session.in_child("team-fixture/nested").is_err());
    assert!(session.in_child("").is_err());
    let requests = server.received_requests().await.expect("requests");
    assert!(
        !requests[0].headers.contains_key("X-Vault-Token"),
        "login carries no bootstrap credential"
    );
}

#[tokio::test]
async fn namespace_state_and_create_report_races_without_provider_text() {
    let server = MockServer::start().await;
    let (client, session) = provisioner(&server).await;
    for (namespace, response, expected) in [
        (
            "team-ready",
            ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"data":{"id":"a","path":"team-ready/","tainted":false}}),
            ),
            NamespaceState::Ready,
        ),
        (
            "team-tainted",
            ResponseTemplate::new(200).set_body_json(
                serde_json::json!({"data":{"id":"b","path":"team-tainted/","tainted":true}}),
            ),
            NamespaceState::Tainted,
        ),
        (
            "team-missing",
            ResponseTemplate::new(404).set_body_json(serde_json::json!({"errors":[]})),
            NamespaceState::Missing,
        ),
    ] {
        Mock::given(method("GET"))
            .and(path(format!("/v1/sys/namespaces/{namespace}")))
            .and(header("X-Vault-Token", "synthetic-token"))
            .respond_with(response)
            .mount(&server)
            .await;
        assert_eq!(
            client
                .namespace_state(&session, namespace, None)
                .await
                .expect("state"),
            expected
        );
    }
    Mock::given(method("POST"))
        .and(path("/v1/sys/namespaces/team-new"))
        .and(body_json(serde_json::json!({})))
        .respond_with(ResponseTemplate::new(200).set_body_json(
            serde_json::json!({"data":{"id":"c","path":"team-new/","tainted":false}}),
        ))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/sys/namespaces/team-racing"))
        .respond_with(rejected(
            "namespace \"team-racing/\" is being created or deleted",
        ))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/sys/namespaces/team-denied"))
        .respond_with(
            ResponseTemplate::new(403)
                .set_body_json(serde_json::json!({"errors":["permission denied"]})),
        )
        .mount(&server)
        .await;
    assert_eq!(
        client
            .create_namespace(&session, "team-new", None)
            .await
            .expect("create"),
        NamespaceCreate::Created
    );
    assert_eq!(
        client
            .create_namespace(&session, "team-racing", None)
            .await
            .expect("race"),
        NamespaceCreate::Racing
    );
    let denied = client
        .create_namespace(&session, "team-denied", None)
        .await
        .expect_err("denied");
    assert_eq!(denied.cause(), Cause::Authentication);
    assert!(!format!("{denied:?} {denied}").contains("permission denied"));
    let child = session.in_child("team-new").expect("child");
    assert!(
        client
            .create_namespace(&child, "team-nested", None)
            .await
            .is_err(),
        "namespaces are created only from the parent"
    );
}

#[tokio::test]
async fn mounts_and_auth_methods_enable_once_and_report_existing_paths() {
    let server = MockServer::start().await;
    let (client, session) = provisioner(&server).await;
    let team = session.in_child("team-fixture").expect("child");
    Mock::given(method("GET"))
        .and(path("/v1/sys/mounts"))
        .and(header("X-Vault-Namespace", "team-fixture"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data":{
                "passwords/":{"type":"kv","options":{"version":"2"},"accessor":"kv_1"},
                "cubbyhole/":{"type":"ns_cubbyhole","options":null},
            }})),
        )
        .mount(&server)
        .await;
    let mounts = client.mounts(&team, None).await.expect("mounts");
    assert_eq!(
        mounts["passwords/"],
        Mount {
            kind: "kv".into(),
            options: [("version".into(), "2".into())].into()
        }
    );
    assert!(mounts["cubbyhole/"].options.is_empty());
    Mock::given(method("POST"))
        .and(path("/v1/sys/mounts/passwords"))
        .and(header("X-Vault-Namespace", "team-fixture"))
        .and(body_json(
            serde_json::json!({"type":"kv","options":{"version":"2"}}),
        ))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/sys/mounts/totp"))
        .respond_with(rejected("path is already in use at totp/"))
        .mount(&server)
        .await;
    assert_eq!(
        client
            .enable_mount(&team, "passwords", &mounts["passwords/"], None)
            .await
            .expect("enable"),
        Enable::Enabled
    );
    let totp = Mount {
        kind: "totp".into(),
        options: BTreeMap::new(),
    };
    assert_eq!(
        client
            .enable_mount(&team, "totp", &totp, None)
            .await
            .expect("in use"),
        Enable::AlreadyInUse
    );
    Mock::given(method("POST"))
        .and(path("/v1/sys/auth/macro"))
        .and(body_json(serde_json::json!({"type":"jwt"})))
        .respond_with(rejected("path is already in use at macro/"))
        .mount(&server)
        .await;
    assert_eq!(
        client
            .enable_auth(&team, "macro", "jwt", None)
            .await
            .expect("in use"),
        Enable::AlreadyInUse
    );
    Mock::given(method("POST"))
        .and(path("/v1/sys/auth/other"))
        .respond_with(rejected("something else"))
        .mount(&server)
        .await;
    let other = client
        .enable_auth(&team, "other", "jwt", None)
        .await
        .expect_err("other 400s stay errors");
    assert_eq!(other.cause(), Cause::Rejected);
    assert!(
        client.mounts(&session, None).await.is_err(),
        "team calls need a child namespace"
    );
}

#[tokio::test]
async fn kv_config_numbers_are_sent_as_strings_and_read_as_numbers() {
    let server = MockServer::start().await;
    let (client, session) = provisioner(&server).await;
    let team = session.in_child("team-fixture").expect("child");
    Mock::given(method("GET"))
        .and(path("/v1/passwords/config"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data":{
                "max_versions":0,"cas_required":false,"delete_version_after":"0s"
            }})),
        )
        .mount(&server)
        .await;
    assert_eq!(
        client.kv_config(&team, None).await.expect("read"),
        Some(KvConfig {
            max_versions: 0,
            cas_required: false
        })
    );
    Mock::given(method("POST"))
        .and(path("/v1/passwords/config"))
        .and(body_json(
            serde_json::json!({"max_versions":"100","cas_required":true}),
        ))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    client
        .write_kv_config(
            &team,
            KvConfig {
                max_versions: 100,
                cas_required: true,
            },
            None,
        )
        .await
        .expect("write");
}

#[tokio::test]
async fn jwt_config_policy_and_role_round_trip_and_missing_is_none() {
    let server = MockServer::start().await;
    let (client, session) = provisioner(&server).await;
    let team = session.in_child("team-fixture").expect("child");
    for missing in [
        "/v1/auth/macro/config",
        "/v1/sys/policies/acl/passwords-service",
        "/v1/auth/macro/role/passwords-service",
        "/v1/auth/macro-lifecycle/role/team-fixture",
    ] {
        Mock::given(method("GET"))
            .and(path(missing))
            .respond_with(
                ResponseTemplate::new(404).set_body_json(serde_json::json!({"errors":[]})),
            )
            .mount(&server)
            .await;
    }
    assert_eq!(client.jwt_config(&team, None).await.expect("config"), None);
    assert_eq!(
        client
            .acl_policy(&team, "passwords-service", None)
            .await
            .expect("policy"),
        None
    );
    assert_eq!(
        client
            .jwt_role(&team, "passwords-service", None)
            .await
            .expect("role"),
        None
    );
    assert_eq!(
        client
            .lifecycle_role(&session, "team-fixture", None)
            .await
            .expect("lifecycle"),
        None
    );

    let role = JwtRoleWrite {
        role_type: "jwt".into(),
        user_claim: "sub".into(),
        bound_subject: "macro-passwords-service".into(),
        bound_audiences: vec!["macro-passwords".into()],
        bound_claims: [("team_id".into(), "fixture".into())].into(),
        claim_mappings: [("audit_id".into(), "audit_id".into())].into(),
        clock_skew_leeway: -1,
        expiration_leeway: -1,
        not_before_leeway: -1,
        token_policies: vec!["passwords-service".into()],
        token_no_default_policy: true,
        token_ttl: Duration::from_secs(60),
        token_max_ttl: Duration::from_secs(60),
        token_explicit_max_ttl: Duration::from_secs(60),
    };
    let wire = serde_json::json!({
        "role_type":"jwt","user_claim":"sub","bound_subject":"macro-passwords-service",
        "bound_audiences":["macro-passwords"],"bound_claims":{"team_id":"fixture"},
        "claim_mappings":{"audit_id":"audit_id"},"clock_skew_leeway":"-1",
        "expiration_leeway":"-1","not_before_leeway":"-1","token_policies":["passwords-service"],
        "token_no_default_policy":true,"token_ttl":"60s","token_max_ttl":"60s",
        "token_explicit_max_ttl":"60s"
    });
    Mock::given(method("POST"))
        .and(path("/v1/auth/macro/role/passwords-service"))
        .and(header("X-Vault-Namespace", "team-fixture"))
        .and(body_json(wire.clone()))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    client
        .write_jwt_role(&team, "passwords-service", &role, None)
        .await
        .expect("write role");
    Mock::given(method("POST"))
        .and(path("/v1/auth/macro-lifecycle/role/team-fixture"))
        .and(body_json(wire))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    client
        .write_lifecycle_role(&session, "team-fixture", &role, None)
        .await
        .expect("write lifecycle role");

    Mock::given(method("GET"))
        .and(path("/v1/auth/macro/role/other"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data":{
                "role_type":"jwt","user_claim":"sub","bound_subject":"macro-passwords-service",
                "bound_audiences":["macro-passwords"],"bound_claims":{"team_id":["a","b"]},
                "claim_mappings":null,"clock_skew_leeway":-1,"expiration_leeway":-1,
                "not_before_leeway":-1,"token_policies":["passwords-service"],
                "token_no_default_policy":true,"token_ttl":60,"token_max_ttl":60,
                "token_explicit_max_ttl":60,"token_period":0,"token_num_uses":0,
                "token_bound_cidrs":[],"groups_claim":""
            }})),
        )
        .mount(&server)
        .await;
    let read = client
        .jwt_role(&team, "other", None)
        .await
        .expect("read")
        .expect("present");
    assert_eq!(read.bound_claims["team_id"], r#"["a","b"]"#);
    assert!(read.claim_mappings.is_empty());
    assert_eq!(read.clock_skew_leeway, -1);
    assert_eq!(read.token_ttl, Duration::from_secs(60));

    Mock::given(method("POST"))
        .and(path("/v1/auth/macro/config"))
        .and(body_json(serde_json::json!({
            "jwt_validation_pubkeys":["synthetic-public-key"],"bound_issuer":"fixture",
            "jwt_supported_algs":["ES256"]
        })))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    client
        .write_jwt_config(
            &team,
            &JwtConfig {
                validation_public_keys: vec!["synthetic-public-key".into()],
                bound_issuer: "fixture".into(),
                supported_algorithms: vec!["ES256".into()],
                ..JwtConfig::default()
            },
            None,
        )
        .await
        .expect("write config");
    Mock::given(method("GET"))
        .and(path("/v1/auth/macro-lifecycle/config"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(serde_json::json!({"data":{
                "jwt_validation_pubkeys":["synthetic-public-key"],"bound_issuer":"fixture",
                "jwt_supported_algs":["ES256"],"jwks_url":"","oidc_discovery_url":"",
                "provider_config":{},"default_role":""
            }})),
        )
        .mount(&server)
        .await;
    let trusted = client
        .lifecycle_config(&session, None)
        .await
        .expect("lifecycle config")
        .expect("present");
    assert_eq!(trusted.validation_public_keys, ["synthetic-public-key"]);
    assert!(!trusted.has_provider_config);

    Mock::given(method("POST"))
        .and(path("/v1/sys/policies/acl/passwords-service"))
        .and(body_json(serde_json::json!({"policy":"path \"x\" {}"})))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    client
        .write_acl_policy(&team, "passwords-service", "path \"x\" {}", None)
        .await
        .expect("write policy");
}

#[tokio::test]
async fn audit_devices_are_read_from_the_parent() {
    let server = MockServer::start().await;
    let (client, session) = provisioner(&server).await;
    Mock::given(method("GET"))
        .and(path("/v1/sys/audit"))
        .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({"data":{
            "passwords/":{"type":"file","options":{"file_path":"stdout","log_raw":"false"},"path":"passwords/"}
        }})))
        .mount(&server)
        .await;
    let devices = client.audit_devices(&session, None).await.expect("audit");
    assert_eq!(devices["passwords/"].options["log_raw"], "false");
    let team = session.in_child("team-fixture").expect("child");
    assert!(client.audit_devices(&team, None).await.is_err());
}
