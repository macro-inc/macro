//! The HTTP control API, browser consent, and fleet manifest.

use std::{collections::BTreeMap, fs};

use connect_vendor_mock::{
    Fault, MockFleet, Recorded,
    fleet::{select_profiles, write_manifest},
    load_profiles,
    manifest::{Advance, ArmFault, ConsentRequest, ControlError, Redirect},
};
use serde_json::{Value, json};

use crate::support::{
    CLIENT_ID, CLIENT_SECRET, authorization_url, exchange, fixtures, http, mcp, profile, query,
    register, str_field, vendor, vendor_with_app,
};

#[tokio::test]
async fn control_consent_exchanges_and_records_only_vendor_calls() {
    let mock = vendor_with_app("acme_ok").await;
    let url = authorization_url(&mock, CLIENT_ID, "read write");
    let control = mock.control_url();
    let response = http()
        .post(format!("{control}/consent"))
        .json(&ConsentRequest {
            authorization_url: url,
            grant: None,
            user: None,
        })
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 200);
    let redirect: Redirect = response.json().await.unwrap();
    assert_eq!(
        query(&redirect.redirect, "state").as_deref(),
        Some("mock-state")
    );
    let code = query(&redirect.redirect, "code").unwrap();
    assert_eq!(
        http()
            .post(format!("{control}/fault"))
            .json(&ArmFault {
                fault: Fault::TokenUnavailable(503),
                times: 0
            })
            .send()
            .await
            .unwrap()
            .status(),
        204
    );
    let tokens: Value = exchange(&mock, CLIENT_ID, Some(CLIENT_SECRET), &code)
        .await
        .json()
        .await
        .unwrap();
    assert!(tokens["access_token"].as_str().is_some());

    let recorded: Recorded = http()
        .get(format!("{control}/recorded"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(recorded.authorizations, 1);
    assert_eq!(recorded.code_exchanges, 1);
    assert_eq!(recorded.token_requests.len(), 1);
    assert_eq!(recorded.requested_scopes, ["read write"]);
}

#[tokio::test]
async fn control_deny_errors_and_methods() {
    let mock = vendor_with_app("acme_ok").await;
    let control = mock.control_url();
    let url = authorization_url(&mock, CLIENT_ID, "read");
    let denied: Redirect = http()
        .post(format!("{control}/deny"))
        .json(&ConsentRequest {
            authorization_url: url,
            grant: Some(vec!["read".into()]),
            user: None,
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        query(&denied.redirect, "error").as_deref(),
        Some("access_denied")
    );
    assert_eq!(
        query(&denied.redirect, "state").as_deref(),
        Some("mock-state")
    );

    let invalid = http()
        .post(format!("{control}/consent"))
        .body("{")
        .send()
        .await
        .unwrap();
    assert_eq!(invalid.status(), 400);
    let error: ControlError = invalid.json().await.unwrap();
    assert_eq!(error.error, "invalid JSON");
    let wrong = http()
        .get(format!("{control}/consent"))
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), 405);
    assert_eq!(wrong.headers()["allow"], "POST");
    let page = http()
        .post(format!("{control}/consent"))
        .json(&ConsentRequest {
            authorization_url: "not a url".into(),
            grant: None,
            user: None,
        })
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), 422);
    let error: ControlError = page.json().await.unwrap();
    assert!(error.error.contains("not a URL"));
    assert_eq!(mock.recorded().authorizations, 1);
}

#[tokio::test]
async fn control_advance_expires_token_and_fault_hits_token_endpoint() {
    let mock = vendor_with_app("acme_ok").await.without_rate_limit();
    let control = mock.control_url();
    let url = authorization_url(&mock, CLIENT_ID, "read");
    let consent: Redirect = http()
        .post(format!("{control}/consent"))
        .json(&ConsentRequest {
            authorization_url: url,
            grant: None,
            user: None,
        })
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let code = query(&consent.redirect, "code").unwrap();
    let tokens: Value = exchange(&mock, CLIENT_ID, Some(CLIENT_SECRET), &code)
        .await
        .json()
        .await
        .unwrap();
    let token = str_field(&tokens, "access_token");
    let advance = http()
        .post(format!("{control}/advance"))
        .json(&Advance { seconds: 43200 })
        .send()
        .await
        .unwrap();
    assert_eq!(advance.status(), 204);
    let expired = mcp(&mock, Some(token), "tools/list", json!({})).await;
    assert_eq!(expired.status(), 200);
    assert_eq!(
        expired.json::<Value>().await.unwrap()["error"],
        "token_expired"
    );

    let armed = http()
        .post(format!("{control}/fault"))
        .json(&ArmFault {
            fault: Fault::TokenUnavailable(503),
            times: 1,
        })
        .send()
        .await
        .unwrap();
    assert_eq!(armed.status(), 204);
    let faulted = crate::support::token(&mock, &[("grant_type", "refresh_token")]).await;
    assert_eq!(faulted.status(), 503);
}

#[tokio::test]
async fn control_consent_meets_armed_faults_like_an_in_process_consent() {
    let mock = vendor("acme_dcr").await;
    let client_id = register(&mock).await;
    let url = authorization_url(&mock, &client_id, "read");
    let control = mock.control_url();
    assert_eq!(
        http()
            .post(format!("{control}/fault"))
            .json(&ArmFault {
                fault: Fault::ForgetClients,
                times: 1
            })
            .send()
            .await
            .unwrap()
            .status(),
        204
    );
    let consent = http()
        .post(format!("{control}/consent"))
        .json(&ConsentRequest {
            authorization_url: url.clone(),
            grant: None,
            user: None,
        })
        .send()
        .await
        .unwrap();
    // The vendor forgot the client, so it shows an error page instead of
    // redirecting: what MockVendor::try_consent answers as Err.
    assert_eq!(consent.status(), 422);
    assert_eq!(mock.recorded().authorizations, 0);
}

#[tokio::test]
async fn browser_consent_escapes_fields_and_submits_to_the_same_flow() {
    let mock = vendor_with_app("acme_ok").await;
    let url = authorization_url(&mock, CLIENT_ID, "read<em>&\"'");
    let page = http().get(&url).send().await.unwrap();
    assert_eq!(page.status(), 200);
    let html = page.text().await.unwrap();
    assert!(html.contains("Authorize acme_ok"));
    assert!(html.contains("read&lt;em&gt;&amp;&quot;&#39;"));
    assert!(!html.contains("<em>"));
    assert!(html.contains("method=\"post\""));
    assert!(html.contains("Allow</button>"));
    assert!(html.contains("Deny</button>"));
    assert_eq!(mock.recorded().authorizations, 0);

    let response = http()
        .post(&url)
        .form(&[("decision", "allow")])
        .send()
        .await
        .unwrap();
    assert_eq!(response.status(), 303);
    let location = response.headers()["location"].to_str().unwrap();
    assert_eq!(query(location, "state").as_deref(), Some("mock-state"));
    assert!(query(location, "code").is_some());

    let denied = http()
        .post(&url)
        .form(&[("decision", "deny")])
        .send()
        .await
        .unwrap();
    assert_eq!(denied.status(), 303);
    assert_eq!(
        query(denied.headers()["location"].to_str().unwrap(), "error").as_deref(),
        Some("access_denied")
    );
}

#[tokio::test]
async fn fleet_manifest_matches_every_loaded_profile() {
    let profiles = load_profiles(&fixtures().join("profiles")).unwrap();
    let expected: BTreeMap<_, _> = profiles
        .iter()
        .map(|(id, profile)| (id.clone(), profile.discovery.api_only))
        .collect();
    let fleet = MockFleet::start(profiles, false).await;
    let manifest = fleet.manifest();
    assert_eq!(manifest.apps.len(), expected.len());
    for (id, app) in &manifest.apps {
        assert_eq!(app.api_only, expected[id]);
        assert!(app.authorization_url.starts_with(&app.origin));
        assert!(app.token_url.starts_with(&app.origin));
        assert!(app.revocation_url.starts_with(&app.origin));
        assert!(app.mcp_url.starts_with(&app.origin));
        assert_eq!(app.control, format!("{}/__mock", app.origin));
        assert_eq!(profile(id).app, id.as_str());
        // The key-only API's key, so the local stack can paste it.
        assert_eq!(
            app.api_key
                .as_deref()
                .map(|key| key.starts_with(&profiles_prefix(id))),
            profile(id).api_key.map(|_| true),
            "{id}"
        );
    }
    let path = std::env::temp_dir().join(format!(
        "connect-vendor-mocks-test-{:032x}.json",
        rand::random::<u128>()
    ));
    write_manifest(&path, &manifest).unwrap();
    let read: connect_vendor_mock::Manifest =
        serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(read, manifest);
    fs::remove_file(path).unwrap();
}

fn profiles_prefix(id: &str) -> String {
    profile(id)
        .api_key
        .map(|api_key| api_key.prefix)
        .unwrap_or_default()
}

#[test]
fn selecting_apps_rejects_unknown_ids_and_deduplicates_repeats() {
    let profiles = load_profiles(&fixtures().join("profiles")).unwrap();
    assert_eq!(
        select_profiles(profiles.clone(), &[]).unwrap().len(),
        profiles.len()
    );
    let selected =
        select_profiles(profiles.clone(), &["acme_ok".into(), "acme_ok".into()]).unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected["acme_ok"], profiles["acme_ok"]);
    assert_eq!(
        select_profiles(profiles, &["missing".into()]).unwrap_err(),
        "unknown app missing"
    );
}
