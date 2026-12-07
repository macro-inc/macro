//! The URL goldens suite ([`connector_testkit::suites::live_urls`]: every
//! Macro Connect app's authorize URL, code exchange and Client ID Metadata
//! Document on each public host equal Connect's) in process, and the
//! matcher it compares with, checked against the goldens alone.

use connector_testkit::suites::live_urls::{
    LEGACY_CALLBACK_PROVIDERS, apps, goldens, matches, param,
};
use connector_testkit::world::{DEV_ORIGIN, InProcess, LEGACY_DEV_ORIGIN, ORIGINS};
use url::Url;

connector_testkit::live_urls_suite!(InProcess);

/// The matcher itself, against the goldens alone (green now): each golden
/// matches itself with its placeholders filled, and a drift in any byte of
/// a parameter is caught.
#[test]
fn fixture_check_the_matcher_fills_placeholders_and_catches_drift() {
    let fill = |g: &str| {
        g.replace("{state}", "s1.abc")
            .replace("{code_challenge}", "c".repeat(43).as_str())
            .replace("{client_id}", "cid")
            .replace("{partition}", "0123456789abcdef0123456789abcdef")
            .replace("{subdomain}", "acme")
    };
    let mut n = 0;
    for origin in ORIGINS {
        for (app_id, golden) in goldens(origin) {
            let url = Url::parse(&fill(&golden)).unwrap_or_else(|e| panic!("{app_id}: {e}"));
            let values = matches(&golden, &url).unwrap_or_else(|e| panic!("{app_id}: {e}"));
            assert_eq!(
                values.get("state").map(String::as_str),
                Some("s1.abc"),
                "{app_id}"
            );
            let redirect = param(&golden, "redirect_uri").unwrap_or_default();
            assert!(
                redirect.starts_with("https://connect"),
                "{app_id}: {redirect}"
            );
            assert!(
                redirect.contains("/v1/oauth/callback"),
                "{app_id}: {redirect}"
            );
            let drifted = Url::parse(
                &fill(&golden).replace("%2Fv1%2Foauth%2Fcallback", "%2Fv1%2Foauth%2Fcallback%2F"),
            )
            .unwrap_or_else(|e| panic!("{app_id}: {e}"));
            assert!(
                matches(&golden, &drifted).is_err(),
                "{app_id}: a trailing slash on the callback is caught"
            );
            n += 1;
        }
    }
    assert_eq!(n, 3 * 58);
}

/// Every golden's callback is its host's, but for the legacy callback app
/// on dev; every CIMD client is its host's document.
#[test]
fn fixture_check_goldens_name_their_own_host() {
    let apps = apps();
    for origin in ORIGINS {
        for (app_id, golden) in goldens(origin) {
            let app = connector_defs::connect_app(&apps, &app_id, None)
                .unwrap_or_else(|| panic!("{app_id}"));
            let redirect = param(&golden, "redirect_uri").unwrap_or_default();
            let legacy = origin == DEV_ORIGIN
                && LEGACY_CALLBACK_PROVIDERS.contains(&app.provider.0.as_str());
            let base = if legacy { LEGACY_DEV_ORIGIN } else { origin };
            assert!(
                redirect.starts_with(&format!("{base}/v1/oauth/callback")),
                "{origin} {app_id}: {redirect}"
            );
            if app.client == connector_defs::ConnectClient::Cimd {
                let client = param(&golden, "client_id").unwrap_or_default();
                assert!(
                    client.starts_with(&format!("{origin}/v1/oauth/")),
                    "{origin} {app_id}: {client}"
                );
                assert!(
                    client.ends_with("/client-metadata.json"),
                    "{origin} {app_id}: {client}"
                );
            }
        }
    }
}
