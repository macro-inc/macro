//! Loading and checking profiles.

use std::{fs, path::PathBuf};

use connect_vendor_mock::{
    MockVendor, Profile, ProfileError, load_profile, load_profiles,
    profile::{ChallengeOn, Refresh, RegistrationKind},
    profiles_dir,
};
use serde_json::{Value, json};

use crate::support::{
    CLIENT_ID, CLIENT_SECRET, REDIRECT_URI, authorization_url, exchange, fixtures, http, mcp,
    query, refresh, str_field,
};

/// Loads the `acme_dcr` fixture after `edit`, from a file named `file` in a
/// directory of the test's own.
fn load_edited(test: &str, file: &str, edit: impl Fn(String) -> String) -> ProfileError {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(test);
    fs::create_dir_all(&directory).unwrap();
    let text = fs::read_to_string(fixtures().join("profiles/acme_dcr.toml")).unwrap();
    let path = directory.join(file);
    fs::write(&path, edit(text)).unwrap();
    load_profile(&path).expect_err("the edited profile should not load")
}

/// The reason an edited `acme_dcr` profile is invalid.
fn invalid(test: &str, from: &str, to: &str) -> String {
    let error = load_edited(test, "acme_dcr.toml", |text| {
        assert!(text.contains(from), "the fixture has no {from:?}");
        text.replace(from, to)
    });
    match error {
        ProfileError::Invalid { reason, .. } => reason,
        other => panic!("expected an invalid profile, got {other}"),
    }
}

#[test]
fn every_fixture_profile_loads() {
    let profiles = load_profiles(&fixtures().join("profiles")).unwrap();
    assert_eq!(
        profiles.keys().collect::<Vec<_>>(),
        [
            "acme_cimd",
            "acme_dcr",
            "acme_drive",
            "acme_form",
            "acme_key",
            "acme_ok",
            "acme_static"
        ]
    );
    assert_eq!(
        profiles["acme_key"].api_key.as_ref().unwrap().prefix,
        "ack_"
    );
    assert!(profiles["acme_cimd"].api_key.is_none());
    let dcr = &profiles["acme_dcr"];
    assert_eq!(dcr.registration.kind, RegistrationKind::Dcr);
    assert_eq!(dcr.token.refresh, Refresh::Rotating);
    assert_eq!(dcr.token.rotation_grace_seconds, 60);
    assert_eq!(dcr.api.rate_limit.as_ref().unwrap().requests, 3);
    let form = &profiles["acme_form"];
    assert_eq!(form.token.access_token_lifetime_seconds, None);
    assert!(form.api.rate_limit.is_none());
    assert_eq!(
        profiles["acme_static"].discovery.challenge_on,
        ChallengeOn::ToolsCall
    );
    assert!(profiles["acme_drive"].discovery.api_only);
}

#[test]
fn a_missing_file_or_directory_is_a_read_error() {
    let missing = fixtures().join("profiles/absent.toml");
    assert!(matches!(
        load_profile(&missing),
        Err(ProfileError::Read { .. })
    ));
    assert!(matches!(
        load_profiles(&fixtures().join("absent")),
        Err(ProfileError::Read { .. })
    ));
}

#[test]
fn unknown_fields_are_parse_errors() {
    for (test, from, to) in [
        ("unknown_top", "[discovery]", "surprise = 1\n\n[discovery]"),
        (
            "unknown_nested",
            "[scopes]",
            "[scopes]\nsometimes_added = []",
        ),
        (
            "unknown_variant",
            "refresh = \"rotating\"",
            "refresh = \"sliding\"",
        ),
    ] {
        let error = load_edited(test, "acme_dcr.toml", |text| text.replace(from, to));
        assert!(
            matches!(error, ProfileError::Parse { .. }),
            "{test}: {error}"
        );
    }
}

#[test]
fn app_must_match_the_file_stem() {
    let error = load_edited("stem", "acme_other.toml", |text| text);
    assert!(error.to_string().contains("acme_other"), "{error}");
}

#[test]
fn sources_must_not_be_empty() {
    let error = load_edited("sources", "acme_dcr.toml", |text| {
        let start = text.find("sources = [").unwrap();
        let end = start + text[start..].find("]\n").unwrap() + 1;
        format!("{}sources = []{}", &text[..start], &text[end..])
    });
    assert!(error.to_string().contains("sources is empty"), "{error}");
}

#[test]
fn the_observation_must_exist_and_parse() {
    let reason = invalid(
        "observed_missing",
        "observations/acme_dcr/metadata.json\"\nchallenge_on",
        "observations/acme_dcr/absent.json\"\nchallenge_on",
    );
    assert!(reason.contains("absent.json"), "{reason}");

    // A file that exists and is JSON, but not an observation.
    let reason = invalid(
        "observed_unparsed",
        "observations/acme_dcr/metadata.json\"\nchallenge_on",
        "observations/acme_dcr/docs.json\"\nchallenge_on",
    );
    assert!(reason.contains("authorization_server"), "{reason}");
}

#[test]
fn token_error_keys_are_oauth_codes_or_observed_vendor_codes() {
    let reason = invalid(
        "error_key",
        "[token.errors.invalid_grant]",
        "[token.errors.made_up_code]",
    );
    assert!(reason.contains("token.errors.made_up_code"), "{reason}");

    // `bad_client_secret` is no RFC's code, but the fixture's docs record it.
    let ok = load_profile(&fixtures().join("profiles/acme_ok.toml")).unwrap();
    assert!(ok.token.errors.contains_key("bad_client_secret"));

    let reason = invalid("error_status", "status = 400", "status = 99");
    assert!(
        reason.contains("token.errors.invalid_grant.status"),
        "{reason}"
    );
}

#[test]
fn rate_limits_must_be_sane() {
    for (test, from, to, expected) in [
        ("limit_requests", "requests = 3", "requests = 0", "requests"),
        (
            "limit_window",
            "window_seconds = 60",
            "window_seconds = 0",
            "window_seconds",
        ),
        ("limit_status", "status = 429", "status = 200", "status"),
        (
            "limit_header_name",
            "Retry-After = ",
            "\"Retry After\" = ",
            "header name",
        ),
        (
            "limit_header_value",
            "X-RateLimit-Limit = \"3\"",
            "X-RateLimit-Limit = \"3\\n\"",
            "header value",
        ),
    ] {
        let reason = invalid(test, from, to);
        assert!(
            reason.contains("api.rate_limit") && reason.contains(expected),
            "{test}: {reason}"
        );
    }
}

#[test]
fn contradictions_are_rejected() {
    for (test, from, to, expected) in [
        (
            "grace_without_rotation",
            "refresh = \"rotating\"",
            "refresh = \"static\"",
            "rotation_grace_seconds",
        ),
        (
            "zero_lifetime",
            "access_token_lifetime_seconds = 3600",
            "access_token_lifetime_seconds = 0",
            "access_token_lifetime_seconds",
        ),
        (
            "no_auth_method",
            "token_endpoint_auth_methods = [\"client_secret_basic\", \"client_secret_post\", \"none\"]",
            "token_endpoint_auth_methods = [\"private_key_jwt\"]",
            "token_endpoint_auth_methods",
        ),
        (
            "cimd_unadvertised",
            "kind = \"dcr\"",
            "kind = \"cimd\"",
            "client_id_metadata_document_supported",
        ),
        (
            "expired_status",
            "status = 401",
            "status = 302",
            "api.expired_token.status",
        ),
    ] {
        let reason = invalid(test, from, to);
        assert!(reason.contains(expected), "{test}: {reason}");
    }
}

#[test]
fn dcr_needs_a_registration_endpoint_in_the_observation() {
    let text = fs::read_to_string(fixtures().join("profiles/acme_form.toml")).unwrap();
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("dcr_unadvertised");
    fs::create_dir_all(&directory).unwrap();
    let path = directory.join("acme_form.toml");
    fs::write(&path, text.replace("kind = \"own_app\"", "kind = \"dcr\"")).unwrap();
    let error = load_profile(&path).unwrap_err();
    assert!(
        error.to_string().contains("registration_endpoint"),
        "{error}"
    );
}

/// The profiles builder's files, when there are any: each loads, its mock
/// starts on the vendor's paths, and a connection lives a whole life on it.
#[tokio::test]
async fn every_real_profile_loads_and_serves_a_whole_lifecycle() {
    let directory = profiles_dir();
    if !directory.is_dir() {
        return;
    }
    let profiles = load_profiles(&directory).unwrap_or_else(|error| panic!("{error}"));
    for (app, profile) in profiles {
        // An account's own client on its own connection URL: that lifecycle
        // is `zendesk.rs`.
        if profile.discovery.connection_id.is_some() {
            continue;
        }
        let mock = MockVendor::start(profile.clone()).await;
        let origin = mock.uri();
        for url in [
            mock.mcp_url(),
            mock.authorization_url(),
            mock.token_url(),
            mock.revocation_url(),
        ] {
            assert!(url.starts_with(&origin), "{app}: {url} is not on the mock");
        }
        lifecycle(&app, &profile, mock).await;
    }
}

/// Registers or configures a client the way the profile's vendor takes one,
/// connects, calls the API, refreshes, and revokes.
async fn lifecycle(app: &str, profile: &Profile, mock: MockVendor) {
    let methods = &profile.registration.token_endpoint_auth_methods;
    let accepts = |method: &str| methods.iter().any(|accepted| accepted == method);
    // A public client where the vendor takes one, as Connect registers.
    let secret = (!accepts("none")).then_some(CLIENT_SECRET);
    // A confidential client posts its secret in the form, as `exchange` does.
    let method = if secret.is_some() {
        "client_secret_post"
    } else {
        "none"
    };
    let (mock, client_id, secret) = match profile.registration.kind {
        RegistrationKind::Dcr => {
            let response = http()
                .post(format!("{}{}", mock.uri(), registration_path(profile)))
                .json(&json!({
                    "client_name": "Macro Connect",
                    "redirect_uris": [REDIRECT_URI],
                    "grant_types": ["authorization_code", "refresh_token"],
                    "response_types": ["code"],
                    "token_endpoint_auth_method": method,
                }))
                .send()
                .await
                .unwrap();
            assert_eq!(response.status(), 201, "{app}: registration");
            let registered: Value = response.json().await.unwrap();
            let client_id = str_field(&registered, "client_id").to_owned();
            let secret = secret.map(|_| str_field(&registered, "client_secret").to_owned());
            (mock, client_id, secret)
        }
        RegistrationKind::Cimd => (
            mock,
            "https://connect.example/oauth/client-metadata.json".to_owned(),
            None,
        ),
        RegistrationKind::OwnApp => (
            mock.with_client(CLIENT_ID, secret),
            CLIENT_ID.to_owned(),
            secret.map(str::to_owned),
        ),
    };
    let secret = secret.as_deref();

    // The scope a refresh token needs, when the vendor gates it on one.
    let scope = match &profile.token.refresh_requires_scope {
        Some(needed) => format!("mock.read {needed}"),
        None => "mock.read".to_owned(),
    };
    let redirect = mock
        .consent(&authorization_url(&mock, &client_id, &scope), None)
        .await;
    let code = query(&redirect, "code").unwrap_or_else(|| panic!("{app}: no code in {redirect}"));
    let response = exchange(&mock, &client_id, secret, &code).await;
    assert_eq!(response.status(), 200, "{app}: code exchange");
    let tokens: Value = response.json().await.unwrap();
    let access_token = str_field(&tokens, "access_token");
    assert_eq!(
        tokens["expires_in"].as_u64(),
        profile.token.access_token_lifetime_seconds,
        "{app}"
    );
    assert_eq!(
        tokens.get("refresh_token").is_some(),
        profile.token.refresh != Refresh::None,
        "{app}"
    );

    if profile.discovery.api_only {
        let files = http()
            .get(format!("{}/drive/v3/files", mock.mcp_url()))
            .bearer_auth(access_token)
            .send()
            .await
            .unwrap();
        assert_eq!(files.status(), 200, "{app}: files.list");
    } else {
        // What rmcp's discovery needs of an unauthenticated GET: a 401 with
        // a challenge, or a 405 that sends it to the well-known paths.
        let probe = http().get(mock.mcp_url()).send().await.unwrap();
        let expected = match profile.discovery.challenge_on {
            ChallengeOn::Initialize => 401,
            ChallengeOn::ToolsCall => 405,
        };
        assert_eq!(probe.status(), expected, "{app}: unauthenticated GET");
        let listed = mcp(&mock, Some(access_token), "tools/list", json!({})).await;
        assert_eq!(listed.status(), 200, "{app}: tools/list");
    }

    // A key-only API takes the user's key and refuses the OAuth token.
    if let (Some(key), Some(url)) = (mock.api_key(), mock.api_key_check_url()) {
        for (bearer, works) in [(key.as_str(), true), (access_token, false)] {
            let response = http().get(&url).bearer_auth(bearer).send().await.unwrap();
            assert_eq!(
                response.status().is_success(),
                works,
                "{app}: the key API's check read"
            );
        }
    }

    if let Some(refresh_token) = tokens["refresh_token"].as_str() {
        let response = refresh(&mock, &client_id, secret, refresh_token).await;
        assert_eq!(response.status(), 200, "{app}: refresh");
        let refreshed: Value = response.json().await.unwrap();
        assert_eq!(
            refreshed.get("refresh_token").is_some(),
            profile.token.refresh == Refresh::Rotating,
            "{app}"
        );
    }

    let revoked = http()
        .post(mock.revocation_url())
        .form(&[("token", access_token)])
        .send()
        .await
        .unwrap();
    assert_eq!(revoked.status(), 200, "{app}: revocation");
    assert_eq!(mock.recorded().revocations, 1, "{app}");
}

/// The path of the vendor's registration endpoint, from the observation.
fn registration_path(profile: &Profile) -> String {
    let observed = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(&profile.discovery.observed);
    let observation: Value = serde_json::from_str(&fs::read_to_string(observed).unwrap()).unwrap();
    let endpoint = str_field(
        &observation["authorization_server"],
        "registration_endpoint",
    );
    url::Url::parse(endpoint).unwrap().path().to_owned()
}
