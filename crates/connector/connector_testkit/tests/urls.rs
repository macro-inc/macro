//! URL goldens: Macro Connect's OAuth apps keep working because every URL a
//! vendor holds stays byte for byte what it is today, on all three public
//! hosts (`connect.macro.com`, `connect.dev.macro.com` and the legacy
//! `connect-dev.macro.com`).
//!
//! For each host, against the fixtures in `fixtures/urls/<host>/`: an
//! own-client authorize URL carries the exact callback as `redirect_uri` (and
//! the code exchange repeats it) and the installed client's ID; a CIMD
//! authorize URL carries the exact metadata document URL as `client_id`; the
//! hosted page is `https://<host>/connect/<session>`; and the Client ID
//! Metadata Document is the fixture, byte for byte.

use std::path::PathBuf;

use connector_core::model::Screen;
use connector_testkit::World;
use connector_testkit::modes;
use connector_testkit::vendor::Consent;
use connector_testkit::world::flow::{is_refused, query};
use connector_testkit::world::{CALLBACK_PATH, CLIENT_METADATA_PATH, ORIGINS};
use url::Url;

const SEED: u64 = 0x0b1;

fn host(origin: &str) -> &str {
    origin.trim_start_matches("https://")
}

/// A fixture's value: the file without its one trailing newline.
fn fixture(origin: &str, file: &str) -> String {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "fixtures",
        "urls",
        host(origin),
        file,
    ]
    .iter()
    .collect();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.strip_suffix('\n')
        .unwrap_or_else(|| panic!("{} must end in one newline", path.display()))
        .to_owned()
}

fn approve() -> Consent {
    Consent::Approve {
        account: "alice".into(),
    }
}

#[test]
fn fixture_check_url_fixtures_name_their_own_host() {
    for origin in ORIGINS {
        let callback = fixture(origin, "callback.txt");
        let client_id = fixture(origin, "client_id.txt");
        assert_eq!(callback, format!("{origin}{CALLBACK_PATH}"));
        assert_eq!(client_id, format!("{origin}{CLIENT_METADATA_PATH}"));
        let doc: serde_json::Value =
            serde_json::from_str(&fixture(origin, "client-metadata.json")).expect("JSON");
        assert_eq!(doc["client_id"], client_id.as_str());
        assert_eq!(doc["redirect_uris"], serde_json::json!([callback]));
        assert_eq!(doc["client_name"], "Macro Connect");
        assert_eq!(doc["token_endpoint_auth_method"], "none");
        assert!(doc.get("logo_uri").is_none(), "no logo, as today");
    }
}

#[tokio::test]
async fn own_client_authorize_urls_carry_the_exact_callback_and_client_id_on_every_host() {
    for origin in ORIGINS {
        let world = World::new(SEED, origin, vec![modes::oauth_code()]);
        let mode = world.mode("oauth_code").clone();
        let callback = fixture(origin, "callback.txt");
        let client = world.installed[&mode.profile.name]
            .clients
            .as_ref()
            .expect("an own OAuth client")
            .current
            .id
            .clone();
        let ada = World::user("ada");

        let at = world.to_vendor(&ada, &mode, "alice").await;
        let q = query(&at.url);
        assert_eq!(q.get("redirect_uri"), Some(&callback), "{origin}");
        assert_eq!(q.get("client_id"), Some(&client.0), "{origin}");

        // The vendor holds the callback exactly; the exchange repeats it.
        let back = world
            .consent_at_vendor(&at, &approve())
            .unwrap_or_else(|r| panic!("{origin}: the vendor refused: {r:?}"));
        let sent = world.vendor.requests().len();
        let screen = world.arrive(back).await;
        assert!(
            matches!(screen, Ok(Screen::Done { .. })),
            "{origin}: {screen:?}"
        );
        let exchange = world.vendor.requests()[sent..]
            .iter()
            .find(|s| {
                url::form_urlencoded::parse(&s.body)
                    .any(|(k, v)| k == "grant_type" && v == "authorization_code")
            })
            .cloned()
            .unwrap_or_else(|| panic!("{origin}: no code exchange"));
        let redirect = url::form_urlencoded::parse(&exchange.body)
            .find(|(k, _)| k == "redirect_uri")
            .map(|(_, v)| v.into_owned());
        assert_eq!(
            redirect,
            Some(callback),
            "{origin}: the exchange's redirect_uri"
        );
    }
}

#[tokio::test]
async fn cimd_authorize_urls_carry_the_exact_metadata_document_url_on_every_host() {
    for origin in ORIGINS {
        let world = World::new(SEED, origin, vec![modes::mcp_cimd()]);
        let mode = world.mode("mcp_cimd").clone();
        let at = world.to_vendor(&World::user("ada"), &mode, "alice").await;
        let q = query(&at.url);
        assert_eq!(
            q.get("client_id"),
            Some(&fixture(origin, "client_id.txt")),
            "{origin}"
        );
        assert_eq!(
            q.get("redirect_uri"),
            Some(&fixture(origin, "callback.txt")),
            "{origin}"
        );
        // The authorization server fetches the document at that URL and
        // accepts the client it describes.
        world
            .consent_at_vendor(&at, &approve())
            .unwrap_or_else(|r| panic!("{origin}: the server refused the CIMD client: {r:?}"));
    }
}

#[tokio::test]
async fn the_hosted_page_is_connect_and_the_session_id_on_every_host() {
    for origin in ORIGINS {
        let world = World::new(SEED, origin, vec![modes::oauth_code()]);
        let mode = world.mode("oauth_code").clone();
        let session = world
            .begin(&World::user("ada"), &mode)
            .await
            .expect("begin");
        assert_eq!(
            session.url.as_str(),
            format!("{origin}/connect/{}", session.id.0),
            "{origin}"
        );
    }
}

#[tokio::test]
async fn the_client_metadata_document_is_byte_identical_on_every_host() {
    for origin in ORIGINS {
        let world = World::new(SEED, origin, vec![modes::mcp_cimd()]);
        let host = Url::parse(origin).unwrap().host_str().unwrap().to_owned();
        let served = world.service.client_metadata_document(&host).unwrap();
        assert_eq!(
            String::from_utf8_lossy(&served),
            fixture(origin, "client-metadata.json"),
            "{origin}"
        );
    }
}

#[tokio::test]
async fn a_callback_without_state_never_exchanges_a_code() {
    let world = World::new(SEED, ORIGINS[0], vec![modes::oauth_code()]);
    let mode = world.mode("oauth_code").clone();
    let code = world.canaries.mint("marketplace_code");
    let res = world
        .arrive([("code".to_owned(), code)].into_iter().collect())
        .await;
    assert!(is_refused(&res), "{res:?}");
    assert!(world.vendor.requests().is_empty(), "nothing was sent");
    assert_eq!(world.vendor.stats(&mode.profile.name).code_exchanges, 0);
    world.assert_no_canary_leaked();
}

/// Macro Connect answers a callback with `code` and no `state` (an install
/// started from a vendor's marketplace listing) with an "Installed" page.
/// `HostedFlow::callback` returns a `Screen`, and `Screen` has no page of
/// the service's own: `Done` always means "back to Macro's callback", which
/// a stateless callback has no session for. Nearest compiling form: a
/// redirect to the service's own `/installed` page.
#[tokio::test]
#[ignore = "needs interface change: a Screen for the service's own pages (Macro Connect's \"Installed\" page for a marketplace install's stateless callback)"]
async fn a_marketplace_install_callback_shows_the_installed_page() {
    for origin in ORIGINS {
        let world = World::new(SEED, origin, vec![modes::app_install()]);
        let res = world
            .arrive(
                [("code".to_owned(), world.canaries.mint("marketplace_code"))]
                    .into_iter()
                    .collect(),
            )
            .await;
        match res {
            Ok(Screen::Done { redirect }) => {
                assert_eq!(redirect.as_str(), format!("{origin}/installed"))
            }
            other => panic!("{origin}: {other:?}"),
        }
        assert!(world.vendor.requests().is_empty(), "never an exchange");
    }
}
