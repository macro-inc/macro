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
//!
//! And dev as it is deployed: one deployment on `connect.dev.macro.com`
//! that also answers on the legacy `connect-dev.macro.com`, which is still
//! the callback the Slack-like app holds. Each app's authorize request and
//! code exchange carry the callback its vendor holds, and each host serves
//! its own Client ID Metadata Document.

use crate::world::Implementation;
use std::path::PathBuf;

use crate::World;
use crate::modes::{self, Mode};
use crate::vendor::{Consent, Seen};
use crate::world::flow::{query, without_query};
use crate::world::{DEV_ORIGIN, LEGACY_DEV_ORIGIN, ORIGINS, PROD_ORIGIN};
use connector_core::model::{Error, Screen};
use url::Url;

const SEED: u64 = 0x0b1;

fn host(origin: &str) -> &str {
    origin.trim_start_matches("https://")
}

/// A fixture's value: the file without its one trailing newline.
pub fn fixture(origin: &str, file: &str) -> String {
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

/// Own client authorize urls carry the exact callback and client id on every host.
pub async fn own_client_authorize_urls_carry_the_exact_callback_and_client_id_on_every_host(
    imp: &dyn Implementation,
) {
    for origin in ORIGINS {
        let world = World::new(imp, SEED, origin, vec![modes::oauth_code()]).await;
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

/// Cimd authorize urls carry the exact metadata document url on every host.
pub async fn cimd_authorize_urls_carry_the_exact_metadata_document_url_on_every_host(
    imp: &dyn Implementation,
) {
    for origin in ORIGINS {
        let world = World::new(imp, SEED, origin, vec![modes::mcp_cimd()]).await;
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

/// The hosted page is connect and the session id on every host.
pub async fn the_hosted_page_is_connect_and_the_session_id_on_every_host(imp: &dyn Implementation) {
    for origin in ORIGINS {
        let world = World::new(imp, SEED, origin, vec![modes::oauth_code()]).await;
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

/// The client metadata document is byte identical on every host.
pub async fn the_client_metadata_document_is_byte_identical_on_every_host(
    imp: &dyn Implementation,
) {
    for origin in ORIGINS {
        let world = World::new(imp, SEED, origin, vec![modes::mcp_cimd()]).await;
        let host = Url::parse(origin).unwrap().host_str().unwrap().to_owned();
        let served = world
            .service
            .client_metadata_document(&host, None)
            .await
            .unwrap();
        assert_eq!(
            String::from_utf8_lossy(&served),
            fixture(origin, "client-metadata.json"),
            "{origin}"
        );
    }
}

/// A callback with a `code` and no `state` names no flow of the service's:
/// it shows the "Installed" page (below), the code is never exchanged and
/// nothing is stored.
pub async fn a_callback_without_state_never_exchanges_a_code(imp: &dyn Implementation) {
    let world = World::new(imp, SEED, ORIGINS[0], vec![modes::oauth_code()]).await;
    let mode = world.mode("oauth_code").clone();
    let code = world.canaries.mint("marketplace_code");
    let res = world
        .arrive([("code".to_owned(), code)].into_iter().collect())
        .await;
    assert!(
        matches!(&res, Ok(Screen::Done { redirect })
            if redirect.as_str() == format!("{}/installed", ORIGINS[0])),
        "{res:?}"
    );
    assert!(world.vendor.requests().is_empty(), "nothing was sent");
    assert_eq!(world.vendor.stats(&mode.profile.name).code_exchanges, 0);
    assert!(world.connections.rows().is_empty(), "nothing was stored");
    world.assert_no_canary_leaked();
}

/// Macro Connect answers a callback with `code` and no `state` (an install
/// started from a vendor's marketplace listing) with an "Installed" page.
/// On today's types that is `Screen::Done` redirecting to the service's
/// own `/installed` page (a stateless callback has no session, so no
/// Macro callback to go back to).
pub async fn a_marketplace_install_callback_shows_the_installed_page(imp: &dyn Implementation) {
    for origin in ORIGINS {
        let world = World::new(imp, SEED, origin, vec![modes::app_install()]).await;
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

/// Dev as deployed: public origin `connect.dev.macro.com`, alias
/// `connect-dev.macro.com` holding the Slack-like app's callback.
async fn dev_deployment(imp: &dyn Implementation) -> World {
    World::with_aliases(
        imp,
        SEED,
        DEV_ORIGIN,
        &[(LEGACY_DEV_ORIGIN, &["nested_token"])],
        vec![
            modes::oauth_code(),
            modes::nested_token(),
            modes::mcp_cimd(),
        ],
    )
    .await
}

fn redirect_uri_of(seen: &Seen) -> Option<String> {
    url::form_urlencoded::parse(&seen.body)
        .find(|(k, _)| k == "redirect_uri")
        .map(|(_, v)| v.into_owned())
}

/// Runs `mode`'s flow by hand in `world` and returns the authorize URL's
/// `redirect_uri` and the code exchange's. The browser follows the vendor
/// wherever it sends it, so a callback on the alias reaches the service.
async fn redirect_uris(world: &World, mode: &Mode) -> (Option<String>, Option<String>) {
    let at = world.to_vendor(&World::user("ada"), mode, "alice").await;
    let authorize = query(&at.url).get("redirect_uri").cloned();
    let back = world
        .vendor
        .browse(&at.url, &approve())
        .unwrap_or_else(|r| panic!("mode {}: the vendor refused: {r:?}", mode.name));
    assert_eq!(
        without_query(&back),
        world.callbacks[mode.name].as_str(),
        "mode {}: the vendor sends the browser to the callback it holds",
        mode.name
    );
    let sent = world.vendor.requests().len();
    let screen = world.arrive(query(&back)).await;
    assert!(
        matches!(screen, Ok(Screen::Done { .. })),
        "mode {}: {screen:?}",
        mode.name
    );
    let exchange = world.vendor.requests()[sent..]
        .iter()
        .find(|s| {
            url::form_urlencoded::parse(&s.body)
                .any(|(k, v)| k == "grant_type" && v == "authorization_code")
        })
        .and_then(redirect_uri_of);
    (authorize, exchange)
}

/// Dev sends the legacy callback for the apps that hold it and its own for the rest.
pub async fn dev_sends_the_legacy_callback_for_the_apps_that_hold_it_and_its_own_for_the_rest(
    imp: &dyn Implementation,
) {
    let world = dev_deployment(imp).await;
    let legacy = fixture(LEGACY_DEV_ORIGIN, "callback.txt");
    let own = fixture(DEV_ORIGIN, "callback.txt");
    assert_ne!(legacy, own);

    let slack_like = world.mode("nested_token").clone();
    let (authorize, exchange) = redirect_uris(&world, &slack_like).await;
    assert_eq!(
        authorize.as_ref(),
        Some(&legacy),
        "nested_token's authorize request"
    );
    assert_eq!(
        exchange.as_ref(),
        Some(&legacy),
        "nested_token's code exchange"
    );

    let other = world.mode("oauth_code").clone();
    let (authorize, exchange) = redirect_uris(&world, &other).await;
    assert_eq!(
        authorize.as_ref(),
        Some(&own),
        "oauth_code's authorize request"
    );
    assert_eq!(exchange.as_ref(), Some(&own), "oauth_code's code exchange");
    world.assert_no_canary_leaked();
}

/// Dev serves each host its own client metadata document.
pub async fn dev_serves_each_host_its_own_client_metadata_document(imp: &dyn Implementation) {
    let world = dev_deployment(imp).await;
    for origin in [DEV_ORIGIN, LEGACY_DEV_ORIGIN] {
        let served = world
            .service
            .client_metadata_document(host(origin), None)
            .await
            .unwrap_or_else(|e| panic!("{origin}: {e:?}"));
        assert_eq!(
            String::from_utf8_lossy(&served),
            fixture(origin, "client-metadata.json"),
            "{origin}"
        );
    }
    for other in [
        host(PROD_ORIGIN),
        "evil.example",
        "connect.dev.macro.com.evil.example",
    ] {
        assert_eq!(
            world.service.client_metadata_document(other, None).await,
            Err(Error::NotFound),
            "{other} isn't a host of this deployment"
        );
    }
}
