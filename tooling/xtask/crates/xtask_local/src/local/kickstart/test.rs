use super::*;

fn env(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

#[test]
fn google_idp_requires_a_real_client_secret() {
    // The legacy Doppler placeholder is a Secrets-Manager key NAME, not a
    // secret — building IdPs from it would bake a broken FusionAuth config
    // into the init snapshot.
    assert!(
        GoogleIdp::from_env(&env(&[
            ("GOOGLE_CLIENT_ID", "abc.apps.googleusercontent.com"),
            ("GOOGLE_CLIENT_SECRET_KEY", "google-client-secret-dev"),
        ]))
        .is_none()
    );
    assert!(GoogleIdp::from_env(&env(&[])).is_none());
    assert!(
        GoogleIdp::from_env(&env(&[
            ("GOOGLE_CLIENT_ID", ""),
            ("GOOGLE_CLIENT_SECRET_KEY", "GOCSPX-real"),
        ]))
        .is_none()
    );

    let ok = GoogleIdp::from_env(&env(&[
        ("GOOGLE_CLIENT_ID", "abc.apps.googleusercontent.com"),
        ("GOOGLE_CLIENT_SECRET_KEY", "GOCSPX-real"),
    ]))
    .expect("a real client id + GOCSPX secret must parse");
    assert_eq!(ok.client_id, "abc.apps.googleusercontent.com");
    assert_eq!(ok.client_secret, "GOCSPX-real");
}

#[test]
fn kickstart_without_google_has_no_idp_requests() {
    let doc = build(
        redirect_urls(3000, 8080, &["https://localhost:8085".to_string()]),
        "function populate() {}",
        "function reconcile() {}",
        None,
        None,
    );
    let urls: Vec<&str> = doc["requests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["url"].as_str().unwrap())
        .collect();
    assert!(
        !urls.iter().any(|u| u.contains("/api/identity-provider")),
        "no Google client -> no IdP requests: {urls:?}"
    );
}

#[test]
fn kickstart_with_google_adds_lambda_and_both_idps_after_the_application() {
    let google = GoogleIdp {
        client_id: "abc.apps.googleusercontent.com".into(),
        client_secret: "GOCSPX-real".into(),
        authorization_endpoint: "http://localhost:8480/o/oauth2/v2/auth".into(),
        token_endpoint: "http://gmail-emulator:8080/token".into(),
        userinfo_endpoint: "http://gmail-emulator:8080/v1/userinfo".into(),
    };
    let doc = build(
        redirect_urls(3000, 8080, &["https://localhost:8085".to_string()]),
        "function populate() {}",
        "function reconcile() {}",
        Some(&google),
        None,
    );
    let requests = doc["requests"].as_array().unwrap();

    let pos = |needle: &str| {
        requests
            .iter()
            .position(|r| r["url"].as_str().unwrap().contains(needle))
            .unwrap_or_else(|| panic!("missing request for {needle}"))
    };
    let app = pos(identity::APPLICATION_ID);
    let reconcile = pos(identity::RECONCILE_LAMBDA_ID);
    let google_idp = pos(identity::GOOGLE_IDP_ID);
    let gmail_idp = pos(identity::GOOGLE_GMAIL_IDP_ID);
    assert!(app < reconcile && reconcile < google_idp && google_idp < gmail_idp);

    let gmail = &requests[gmail_idp]["body"]["identityProvider"];
    assert_eq!(gmail["name"], "google_gmail");
    assert_eq!(
        gmail["lambdaConfiguration"]["reconcileId"],
        identity::RECONCILE_LAMBDA_ID
    );
    assert_eq!(
        gmail["oauth2"]["client_id"],
        "abc.apps.googleusercontent.com"
    );
    assert!(
        gmail["oauth2"]["scope"]
            .as_str()
            .unwrap()
            .contains("gmail.modify")
    );
    assert_eq!(
        gmail["applicationConfiguration"][identity::APPLICATION_ID]["createRegistration"],
        true
    );

    let plain = &requests[google_idp]["body"]["identityProvider"];
    assert_eq!(plain["name"], "google");
    assert_eq!(
        plain["oauth2"]["authorization_endpoint"],
        "http://localhost:8480/o/oauth2/v2/auth?prompt=consent&access_type=offline"
    );
    assert_eq!(
        plain["oauth2"]["token_endpoint"],
        "http://gmail-emulator:8080/token"
    );

    // The browser-facing endpoint names an instance port, so it stays out of
    // the snapshot key; the in-network ones are the same for every instance.
    let keyed = without_instance_urls(doc.clone());
    let keyed_plain = &keyed["requests"][google_idp]["body"]["identityProvider"]["oauth2"];
    assert!(keyed_plain.get("authorization_endpoint").is_none());
    assert_eq!(
        keyed_plain["token_endpoint"],
        "http://gmail-emulator:8080/token"
    );
    assert_eq!(plain["oauth2"]["scope"], "openid profile email");
    assert!(plain["lambdaConfiguration"].is_null());
}

#[test]
fn kickstart_adopts_the_default_tenant() {
    let doc = build(
        redirect_urls(3000, 8080, &["https://localhost:8085".to_string()]),
        "function populate() {}",
        "function reconcile() {}",
        None,
        None,
    );
    assert_eq!(
        doc["variables"]["defaultTenantId"],
        identity::TENANT_ID,
        "the built-in default tenant must be pinned to the fixed local id"
    );
    let tenant = doc["requests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["url"].as_str().unwrap() == format!("/api/tenant/{}", identity::TENANT_ID))
        .expect("missing tenant request");
    assert_eq!(
        tenant["method"], "PATCH",
        "the tenant is reconfigured in place, not created — local stays single-tenant"
    );
}

#[test]
fn kickstart_user_webhooks_have_timeouts_that_fit_their_work() {
    let doc = build(
        redirect_urls(3000, 8080, &["https://localhost:8085".to_string()]),
        "function populate() {}",
        "function reconcile() {}",
        None,
        None,
    );
    let webhook = |description: &str| {
        doc["requests"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["url"].as_str() == Some("/api/webhook")
                    && r["body"]["webhook"]["description"].as_str() == Some(description)
            })
            .unwrap_or_else(|| panic!("missing webhook {description}"))["body"]["webhook"]
            .clone()
    };

    let create = webhook("Create User Webhook");
    assert_eq!(create["connectTimeout"], 5000);
    assert_eq!(create["readTimeout"], 15000);

    let delete = webhook("Delete User Webhook");
    assert_eq!(delete["connectTimeout"], 5000);
    assert_eq!(delete["readTimeout"], 30000);
}

/// A no-Doppler stack fills these with placeholders so the service's config
/// loader is satisfied. Building the provider from them would bake a broken
/// FusionAuth config into the init snapshot, which reads as a *configured*
/// GitHub connector that fails at the callback rather than an absent one.
#[test]
fn github_idp_requires_a_real_client() {
    assert!(GithubIdp::from_env(&env(&[])).is_none());
    assert!(
        GithubIdp::from_env(&env(&[
            ("GITHUB_CLIENT_ID", "local-github-client"),
            ("GITHUB_CLIENT_SECRET", "local-github-client-secret"),
        ]))
        .is_none()
    );
    assert!(
        GithubIdp::from_env(&env(&[
            ("GITHUB_CLIENT_ID", "Iv23livpJoVJw98dlKCk"),
            ("GITHUB_CLIENT_SECRET", "local-github-client-secret"),
        ]))
        .is_none()
    );
    assert!(
        GithubIdp::from_env(&env(&[
            ("GITHUB_CLIENT_ID", ""),
            ("GITHUB_CLIENT_SECRET", "realsecret"),
        ]))
        .is_none()
    );

    let ok = GithubIdp::from_env(&env(&[
        ("GITHUB_CLIENT_ID", "Iv23livpJoVJw98dlKCk"),
        ("GITHUB_CLIENT_SECRET", "a-real-github-secret"),
    ]))
    .expect("a real github client must parse");
    assert_eq!(ok.client_id, "Iv23livpJoVJw98dlKCk");
    assert_eq!(ok.client_secret, "a-real-github-secret");
    // No Doppler layer, so the local constant stands in.
    assert_eq!(ok.idp_id, identity::GITHUB_IDP_ID);
}

/// `authentication_service` reads `GITHUB_IDP_ID` as config and Doppler
/// overrides it with the dev instance's id. Creating the provider at our own
/// constant instead would put it somewhere the service never looks: starting a
/// link (by name) would work while every link call addressed nothing.
#[test]
fn the_github_idp_id_follows_the_env_the_service_reads() {
    let github = GithubIdp::from_env(&env(&[
        ("GITHUB_CLIENT_ID", "Iv23livpJoVJw98dlKCk"),
        ("GITHUB_CLIENT_SECRET", "a-real-github-secret"),
        ("GITHUB_IDP_ID", "c8014fe7-aeb4-4898-a460-4047e0fdf6d8"),
    ]))
    .expect("a real github client must parse");
    assert_eq!(github.idp_id, "c8014fe7-aeb4-4898-a460-4047e0fdf6d8");

    let doc = build(
        redirect_urls(3000, 8080, &["https://localhost:8085".to_string()]),
        "function populate() {}",
        "function reconcile() {}",
        None,
        Some(&github),
    );
    assert!(
        doc["requests"]
            .as_array()
            .expect("requests")
            .iter()
            .any(|request| request["url"].as_str()
                == Some("/api/identity-provider/c8014fe7-aeb4-4898-a460-4047e0fdf6d8"))
    );
}

/// `authentication_service` resolves this provider by name to start a link and
/// then addresses it by `GITHUB_IDP_ID` for the link itself, so one provider
/// has to answer to both or the two halves address different things.
#[test]
fn the_github_idp_is_created_under_both_the_name_and_the_id_the_service_uses() {
    let github = GithubIdp {
        client_id: "Iv23livpJoVJw98dlKCk".to_string(),
        client_secret: "a-real-github-secret".to_string(),
        idp_id: identity::GITHUB_IDP_ID.to_string(),
    };
    let doc = build(
        redirect_urls(3000, 8080, &["https://localhost:8085".to_string()]),
        "function populate() {}",
        "function reconcile() {}",
        None,
        Some(&github),
    );

    let requests = doc["requests"].as_array().expect("requests");
    let idp = requests
        .iter()
        .find(|request| {
            request["url"]
                .as_str()
                .is_some_and(|url| url.ends_with(identity::GITHUB_IDP_ID))
        })
        .expect("the github identity provider must be created at its fixed id");

    let provider = &idp["body"]["identityProvider"];
    assert_eq!(provider["name"], "github");
    // FusionAuth has no GitHub provider type; it rejects one outright.
    assert_eq!(provider["type"], "OpenIDConnect");
    assert_eq!(provider["enabled"], true);
    // The provider and the service must share one OAuth client.
    assert_eq!(provider["oauth2"]["client_id"], "Iv23livpJoVJw98dlKCk");
    assert_eq!(provider["oauth2"]["client_secret"], "a-real-github-secret");
    assert_eq!(
        provider["applicationConfiguration"][identity::APPLICATION_ID]["enabled"],
        true
    );
}

/// Absent client, absent provider - the connector is plainly unavailable
/// rather than misconfigured.
#[test]
fn kickstart_without_github_creates_no_github_idp() {
    let doc = build(
        redirect_urls(3000, 8080, &["https://localhost:8085".to_string()]),
        "function populate() {}",
        "function reconcile() {}",
        None,
        None,
    );

    assert!(
        !doc["requests"]
            .as_array()
            .expect("requests")
            .iter()
            .any(|request| request["url"]
                .as_str()
                .is_some_and(|url| url.contains(identity::GITHUB_IDP_ID)))
    );
}

fn authorized_redirects(frontend_port: u16, auth_port: u16, proxy_port: u16) -> Vec<String> {
    let doc = build(
        redirect_urls(
            frontend_port,
            auth_port,
            &[format!("https://localhost:{proxy_port}")],
        ),
        "function populate() {}",
        "function reconcile() {}",
        None,
        None,
    );
    doc["requests"]
        .as_array()
        .expect("requests")
        .iter()
        .find(|request| {
            request["url"].as_str()
                == Some(&format!("/api/application/{}", identity::APPLICATION_ID))
        })
        .expect("application request")["body"]["application"]["oauthConfiguration"]
        ["authorizedRedirectURLs"]
        .as_array()
        .expect("authorizedRedirectURLs")
        .iter()
        .filter_map(|url| url.as_str().map(ToOwned::to_owned))
        .collect()
}

/// OAuth callbacks follow the instance proxy now that the agent APIs share a process.
#[test]
fn agent_oauth_redirects_follow_the_instance_proxy_port() {
    let default = authorized_redirects(3000, 8080, 8090);
    assert!(
        default.contains(&"https://localhost:8090/cognition/mcp/servers/auth/callback".to_string()),
        "default instance authorizes its proxy callback: {default:?}"
    );

    // Named instances authorize their own HTTPS proxy port.
    let named = authorized_redirects(31010, 31011, 31019);
    assert!(
        named.contains(&"https://localhost:31019/cognition/mcp/servers/auth/callback".to_string()),
        "named instance must authorize its proxy callback: {named:?}"
    );
    assert!(
        !named.iter().any(|url| url.contains("localhost:8085")),
        "named instance must not keep the retired DCS callback: {named:?}"
    );
}

#[test]
fn agent_oauth_redirects_authorize_the_machine_hostname_and_loopback() {
    let doc = build(
        redirect_urls(
            3000,
            8080,
            &[
                "https://localhost:8090".to_string(),
                "https://devbox.example:8090".to_string(),
            ],
        ),
        "function populate() {}",
        "function reconcile() {}",
        None,
        None,
    );
    let application = doc["requests"]
        .as_array()
        .unwrap()
        .iter()
        .find(|request| request["url"] == format!("/api/application/{}", identity::APPLICATION_ID))
        .unwrap();
    let redirects =
        application["body"]["application"]["oauthConfiguration"]["authorizedRedirectURLs"]
            .as_array()
            .unwrap();
    assert!(redirects.contains(&json!(
        "https://localhost:8090/cognition/mcp/servers/auth/callback"
    )));
    assert!(redirects.contains(&json!(
        "https://devbox.example:8090/cognition/mcp/servers/auth/callback"
    )));
    assert!(redirects.contains(&json!("https://devbox.example:8090/mcp/oauth/callback")));
}

#[test]
fn the_microsoft_idp_discovers_its_endpoints_and_refuses_unverified_domains() {
    let mut doc = build(
        redirect_urls(3000, 8080, &["https://localhost:8085".to_string()]),
        "function populate() {}",
        "function reconcile() {}",
        None,
        None,
    );
    let before = doc["requests"].as_array().unwrap().len();
    let microsoft = MicrosoftIdp {
        client_id: "local-microsoft-client".into(),
        client_secret: "local-microsoft-client-secret".into(),
        issuer: "http://outlook-emulator:8080/common/v2.0".into(),
    };

    add_microsoft_idp(
        &mut doc,
        &microsoft,
        "function reconcile() { /* microsoft */ }",
    );

    let requests = doc["requests"].as_array().unwrap();
    assert_eq!(requests.len(), before + 2);
    let lambda = &requests[before]["body"]["lambda"];
    assert_eq!(lambda["type"], "OpenIDReconcile");
    let provider = &requests[before + 1]["body"]["identityProvider"];
    assert_eq!(provider["name"], "microsoft");
    assert_eq!(provider["lambdaConfiguration"]["reconcileId"], lambda["id"]);
    // Endpoints come from the issuer, so FusionAuth verifies the ID token
    // the lambda reads `xms_edov` from.
    let oauth2 = &provider["oauth2"];
    assert_eq!(oauth2["issuer"], "http://outlook-emulator:8080/common/v2.0");
    assert!(oauth2.get("authorization_endpoint").is_none());
    assert_eq!(oauth2["emailVerifiedClaim"], "xms_edov");
    // The issuer is the same for every instance, so the snapshot key keeps it.
    assert_eq!(
        without_instance_urls(doc.clone()),
        without_instance_urls(doc)
    );
}

#[test]
fn microsoft_reconcile_accepts_only_verified_email_identities() {
    let consumer = json!({
        "email": "user@example.com",
        "tid": "9188040d-6c67-4c5b-b112-36a304b66dad",
        "iss": "https://login.microsoftonline.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0",
        "given_name": "Given", "family_name": "Family", "name": "Given Family",
    });
    let organization = json!({
        "email": "user@example.com", "tid": "organizational-tenant",
        "iss": "https://login.microsoftonline.com/organizational-tenant/v2.0",
    });
    let chosen_name = json!({
        "firstName": "Chosen", "lastName": "Name", "fullName": "Chosen Name",
    });
    let mut cases = vec![
        json!({"token": consumer, "userinfo": {"email": " USER@example.com "}, "accept": true,
            "expected": {"firstName": "Given", "lastName": "Family", "fullName": "Given Family"}}),
        json!({"token": consumer, "userinfo": null, "accept": true}),
        json!({"token": consumer, "user": chosen_name, "accept": true, "expected": chosen_name}),
        json!({"token": organization, "userinfo": consumer, "accept": false}),
        json!({"token": null, "accept": false}),
        json!({"token": {}, "accept": false}),
        json!({"token": organization, "accept": false}),
    ];
    for identity in [&consumer, &organization] {
        for value in [json!(true), json!(1), json!("true"), json!("1")] {
            let mut token = identity.clone();
            token["xms_edov"] = value;
            cases.push(json!({"token": token, "accept": true}));
        }
        for value in [
            json!(false),
            json!(0),
            json!("false"),
            json!("0"),
            Value::Null,
            json!(""),
            json!("TRUE"),
            json!([]),
            json!({}),
        ] {
            let mut token = identity.clone();
            token["xms_edov"] = value;
            cases.push(json!({"token": token, "accept": false}));
        }
        for value in [json!(""), Value::Null] {
            let mut token = identity.clone();
            token["email"] = value;
            token["xms_edov"] = json!(true);
            cases.push(json!({"token": token, "accept": false}));
        }
        let mut token = identity.clone();
        token["xms_edov"] = json!(true);
        cases.push(
            json!({"token": token, "userinfo": {"email": "other@example.com"}, "accept": false}),
        );
    }
    for (claim, value) in [
        ("tid", Value::Null),
        ("iss", Value::Null),
        ("tid", organization["tid"].clone()),
        ("iss", organization["iss"].clone()),
        (
            "iss",
            json!("https://login.microsoftonline.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0/"),
        ),
        (
            "iss",
            json!("https://example.com/9188040d-6c67-4c5b-b112-36a304b66dad/v2.0"),
        ),
    ] {
        let mut token = consumer.clone();
        token[claim] = value;
        cases.push(json!({"token": token, "accept": false}));
    }
    let mut guest = organization.clone();
    guest["idp"] = json!("live.com");
    cases.push(json!({"token": guest, "accept": false}));

    // Execute the deployed source and the flattened form Kickstart consumes.
    let output = std::process::Command::new("node")
        .args([
            "-e",
            r#"
const fs = require('node:fs'), vm = require('node:vm'), assert = require('node:assert/strict');
const raw = fs.readFileSync(process.argv[1], 'utf8');
for (const source of [raw, raw.replace(/\r?\n/g, ' ')]) {
  const reconcile = vm.runInNewContext(source + '; reconcile');
  for (const [index, test] of JSON.parse(process.argv[2]).entries()) {
    const user = test.user || {};
    let accepted = true;
    try { reconcile(user, {}, test.userinfo, test.token, {}); }
    catch { accepted = false; }
    assert.equal(accepted, test.accept, `identity case ${index}`);
    if (test.expected) assert.deepEqual(user, test.expected, `profile case ${index}`);
  }
}
"#,
        ])
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../../infra/stacks/fusionauth-instance/templates/reconcile_microsoft_signin.js"
        ))
        .arg(serde_json::to_string(&cases).expect("serialize identity cases"))
        .env_remove("NODE_OPTIONS")
        .output()
        .expect("run the Microsoft reconcile lambda with Node");

    assert!(
        output.status.success(),
        "Microsoft reconciliation failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
