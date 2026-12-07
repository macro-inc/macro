//! URL goldens: for every Macro Connect OAuth app on each public host, the
//! authorize URL the service builds from this crate's definitions equals the
//! one Connect sends today (`fixtures/authorize/<host>/<app_id>.txt`, made
//! by `fixtures/authorize/generate.py` from Connect's own registry and code,
//! not from these definitions), the code exchange repeats the redirect URI,
//! and each host serves Connect's Client ID Metadata Document.
//!
//! Each app runs in its own world, as its Connect row maps to a provider
//! (`connect_apps.yaml`). A catalog MCP server's vendor serves the
//! discovery documents Connect recorded (`fixtures/discovery/<app>.json`),
//! so the service authorizes at the real endpoints; a DCR registration
//! there answers client `dcr-client`.
//!
//! Placeholders take the service's own value: `{state}`,
//! `{code_challenge}`, `{client_id}` (an own client must be the installed
//! one; a DCR client, the registered one), `{subdomain}`. Connect's
//! per-customer clients (`{partition}`) become the shared ones: new
//! consents use the shared CIMD document and callback (GAPS.md).
//! Parameters are compared byte for byte, encoded, in any order: Connect
//! itself used two orders (its REST flow and rmcp's).
//!
//! Red until `connector_core` implements the connect pipeline; also red for
//! the definitions the fake vendor can't play yet (own-client MCP servers,
//! Zendesk's per-account server).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use connector_core::model::Screen;
use connector_core::provider_def::{ConnectDef, ProviderDef};
use connector_defs::{ConnectApp, Partition};
use connector_testkit::modes::{self, Mode};
use connector_testkit::vendor::Consent;
use connector_testkit::world::flow::query;
use connector_testkit::world::{DEV_ORIGIN, LEGACY_DEV_ORIGIN, ORIGINS};
use connector_testkit::{Profile, World};
use regex::Regex;
use serde_json::{Value, json};
use url::Url;

const SEED: u64 = 0x0b2;
/// How a per-account server's recorded discovery writes the subdomain, and
/// the one alice gets for it.
const SUBDOMAIN_PLACEHOLDER: &str = "{subdomain}";
const RECORDED_SUBDOMAIN: &str = "acme";
/// The client a DCR registration answers.
const DCR_CLIENT: &str = "dcr-client";
/// Connect's legacy callback apps on dev (infra/Pulumi.dev.yaml), as
/// providers: slack (dialpad is pending, so not here).
const LEGACY_CALLBACK_PROVIDERS: [&str; 1] = ["slack"];

fn dir(parts: &[&str]) -> PathBuf {
    parts
        .iter()
        .fold(PathBuf::from(env!("CARGO_MANIFEST_DIR")), |p, s| p.join(s))
}

fn host(origin: &str) -> &str {
    origin.trim_start_matches("https://")
}

/// A fixture's value: the file without its one trailing newline.
fn read(path: &Path) -> String {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    text.strip_suffix('\n')
        .unwrap_or_else(|| panic!("{} must end in one newline", path.display()))
        .to_owned()
}

/// Every authorize golden for `origin`: (Connect app ID, URL).
fn goldens(origin: &str) -> Vec<(String, String)> {
    let d = dir(&["fixtures", "authorize", host(origin)]);
    let mut out: Vec<(String, String)> = std::fs::read_dir(&d)
        .unwrap_or_else(|e| panic!("{}: {e}", d.display()))
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "txt"))
        .map(|p| {
            let stem = p.file_stem().and_then(|s| s.to_str()).unwrap_or_default();
            (stem.replace('@', ":"), read(&p))
        })
        .collect();
    out.sort();
    out
}

fn defs() -> Vec<ProviderDef> {
    connector_defs::definitions().unwrap_or_else(|e| panic!("{e}"))
}

fn apps() -> Vec<ConnectApp> {
    connector_defs::connect_apps().unwrap_or_else(|e| panic!("{e}"))
}

/// The golden with Connect's per-customer client turned into the shared
/// one a Macro-only service sends for new consents.
fn shared(golden: &str, app: &ConnectApp) -> String {
    match app.partition {
        Some(Partition::CimdDocument) => golden.replace(
            "%2Fclients%2F{partition}%2Fclient-metadata.json",
            "%2Fclient-metadata.json",
        ),
        Some(Partition::DcrCallback) => golden.replace("%2Fcallback%2F{partition}", "%2Fcallback"),
        None => golden.to_owned(),
    }
}

/// A fixed JSON answer at each URL.
fn serve_json(mut profile: Profile, urls: &[String], body: &Value) -> Profile {
    for u in urls {
        let url = Url::parse(u).unwrap_or_else(|e| panic!("{u}: {e}"));
        profile = profile.serve(
            &url,
            200,
            &[("content-type", "application/json")],
            body.to_string(),
        );
    }
    profile
}

/// Where a client may look for metadata about `url` (RFC 9728 §3.1 and RFC
/// 8414 §3.1, path inserted or not; OpenID discovery both ways).
fn well_known(url: &str, names: &[&str]) -> Vec<String> {
    let u = Url::parse(url).unwrap_or_else(|e| panic!("{url}: {e}"));
    let origin = u.origin().ascii_serialization();
    let path = u.path().trim_end_matches('/');
    let mut out = Vec::new();
    for name in names {
        out.push(format!("{origin}/.well-known/{name}{path}"));
        out.push(format!("{origin}/.well-known/{name}"));
        out.push(format!("{}/.well-known/{name}", url.trim_end_matches('/')));
    }
    out.sort();
    out.dedup();
    out
}

/// `mode`'s MCP vendor, also serving Connect's recorded discovery for
/// `app_id` and a DCR registration endpoint.
fn with_discovery(mut mode: Mode, app_id: &str, callback: &str) -> Mode {
    let path = dir(&["fixtures", "discovery", &format!("{app_id}.json")]);
    // A per-account server (Zendesk) was recorded for one account, its
    // subdomain written `{subdomain}`: the vendor's alice gets that server.
    let text = read(&path);
    if text.contains(SUBDOMAIN_PLACEHOLDER) {
        mode.profile = mode
            .profile
            .account_config("alice", "subdomain", RECORDED_SUBDOMAIN);
    }
    let text = text.replace(SUBDOMAIN_PLACEHOLDER, RECORDED_SUBDOMAIN);
    let recorded: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}"));
    let prm = &recorded["protected_resource"];
    let asm = &recorded["authorization_server"];
    let server = recorded["mcp_url"].as_str().unwrap_or_default();
    let mut profile = serve_json(
        mode.profile.clone(),
        &well_known(server, &["oauth-protected-resource"]),
        prm,
    );
    let mut issuers: Vec<String> = prm["authorization_servers"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect();
    issuers.extend(asm["issuer"].as_str().map(str::to_owned));
    for issuer in issuers {
        profile = serve_json(
            profile,
            &well_known(
                &issuer,
                &["oauth-authorization-server", "openid-configuration"],
            ),
            asm,
        );
    }
    if let Some(register) = asm["registration_endpoint"].as_str() {
        let client = json!({
            "client_id": DCR_CLIENT,
            "client_id_issued_at": 0,
            "client_name": "Macro Connect",
            "redirect_uris": [callback],
            "grant_types": ["authorization_code", "refresh_token"],
            "response_types": ["code"],
            "token_endpoint_auth_method": "none",
        });
        profile = serve_json(profile, &[register.to_owned()], &client);
    }
    mode.profile = profile;
    mode
}

/// A pattern for a golden piece: literal bytes, with each `{name}`
/// capturing the service's value. Every placeholder value (a state, a PKCE
/// challenge, a client ID, a subdomain, a partition) is unreserved
/// characters only, so a placeholder can't swallow a drifted `%2F`.
fn pattern(golden: &str) -> Regex {
    let mut re = String::from("^");
    let mut rest = golden;
    while let Some(open) = rest.find('{') {
        let close = rest[open..]
            .find('}')
            .map(|c| open + c)
            .unwrap_or(rest.len() - 1);
        re.push_str(&regex::escape(&rest[..open]));
        re.push_str(&format!("(?P<{}>[A-Za-z0-9._~-]+)", &rest[open + 1..close]));
        rest = &rest[close + 1..];
    }
    re.push_str(&regex::escape(rest));
    re.push('$');
    Regex::new(&re).unwrap_or_else(|e| panic!("{golden}: {e}"))
}

/// Raw `key=value` pairs of a query, still encoded.
fn raw_pairs(query: &str) -> Vec<(String, String)> {
    query
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| match p.split_once('=') {
            Some((k, v)) => (k.to_owned(), v.to_owned()),
            None => (p.to_owned(), String::new()),
        })
        .collect()
}

/// Matches the service's URL against a golden: the endpoint byte for byte,
/// then every parameter byte for byte (encoded) in any order, with each
/// placeholder taking one value throughout. Returns the placeholder values,
/// or what differs.
fn matches(golden: &str, actual: &Url) -> Result<BTreeMap<String, String>, String> {
    let (g_prefix, g_query) = golden.split_once('?').unwrap_or((golden, ""));
    let actual = actual.as_str();
    let (a_prefix, a_query) = actual.split_once('?').unwrap_or((actual, ""));
    let mut values: BTreeMap<String, String> = BTreeMap::new();
    let mut problems = Vec::new();
    let take = |re: &Regex, text: &str, values: &mut BTreeMap<String, String>| -> bool {
        let Some(caps) = re.captures(text) else {
            return false;
        };
        for name in re.capture_names().flatten() {
            let v = caps[name].to_owned();
            if values.get(name).is_some_and(|old| *old != v) {
                return false;
            }
            values.insert(name.to_owned(), v);
        }
        true
    };
    if !take(&pattern(g_prefix), a_prefix, &mut values) {
        problems.push(format!("endpoint {a_prefix} is not {g_prefix}"));
    }
    let mut left = raw_pairs(a_query);
    for (k, v) in raw_pairs(g_query) {
        let re = pattern(&v);
        match left
            .iter()
            .position(|(ak, av)| *ak == k && take(&re, av, &mut values.clone()))
        {
            Some(i) => {
                let (_, av) = left.remove(i);
                take(&re, &av, &mut values);
            }
            None => {
                let sent: Vec<&String> = left
                    .iter()
                    .filter(|(ak, _)| *ak == k)
                    .map(|(_, v)| v)
                    .collect();
                problems.push(format!("{k}={v} (sent: {sent:?})"));
            }
        }
    }
    for (k, v) in left {
        problems.push(format!("extra {k}={v}"));
    }
    if problems.is_empty() {
        Ok(values)
    } else {
        Err(problems.join("; "))
    }
}

/// The decoded value of `key` in a golden or URL query.
fn param(url: &str, key: &str) -> Option<String> {
    let q = url
        .split_once('?')?
        .1
        .replace('{', "%7B")
        .replace('}', "%7D");
    url::form_urlencoded::parse(q.as_bytes())
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.replace("%7B", "{").replace("%7D", "}"))
}

/// The world `app`'s row runs in on `origin`, with its mode: dev serves
/// the legacy host for the legacy callback apps.
fn world_for(
    origin: &str,
    app: &ConnectApp,
    golden: &str,
    all: &[ProviderDef],
) -> Result<(World, Mode), String> {
    let def = all
        .iter()
        .find(|d| d.id == app.provider)
        .ok_or_else(|| format!("no definition {}", app.provider.0))?;
    let name: &'static str = Box::leak(def.id.0.clone().into_boxed_str());
    let mut mode =
        modes::of_def(name, def.clone(), all).map_err(|e| format!("no vendor can play it: {e}"))?;
    if matches!(def.connect, Some(ConnectDef::McpOauth { .. })) {
        let callback = param(golden, "redirect_uri").unwrap_or_default();
        let app_id = app.app_id.split(':').next().unwrap_or_default();
        mode = with_discovery(mode, app_id, &callback);
    }
    let legacy = origin == DEV_ORIGIN && LEGACY_CALLBACK_PROVIDERS.contains(&name);
    let aliases: Vec<(&str, &[&str])> = if legacy {
        vec![(LEGACY_DEV_ORIGIN, std::slice::from_ref(&mode.name))]
    } else {
        vec![]
    };
    let world = World::with_aliases(SEED, origin, &aliases, vec![mode.clone()]);
    Ok((world, mode))
}

/// Runs `check` for every app's golden on every host, reporting every
/// failure by host and app.
async fn each_golden<F>(check: F)
where
    F: AsyncFn(&World, &Mode, &ConnectApp, &str) -> Result<(), String>,
{
    let all = defs();
    let apps = apps();
    let mut failures = Vec::new();
    let mut checked = 0;
    for origin in ORIGINS {
        for (app_id, golden) in goldens(origin) {
            checked += 1;
            let at = format!("{} {app_id}", host(origin));
            let Some(app) = connector_defs::connect_app(&apps, &app_id, None) else {
                failures.push(format!("{at}: no entry in connect_apps.yaml"));
                continue;
            };
            let golden = shared(&golden, app);
            match world_for(origin, app, &golden, &all) {
                Ok((world, mode)) => {
                    if let Err(e) = check(&world, &mode, app, &golden).await {
                        failures.push(format!("{at} ({}): {e}", app.provider.0));
                    }
                }
                Err(e) => failures.push(format!("{at} ({}): {e}", app.provider.0)),
            }
        }
    }
    assert_eq!(checked, 3 * 58, "56 apps and 2 REST rows on 3 hosts");
    assert!(
        failures.is_empty(),
        "{} of {checked} goldens fail:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[tokio::test]
async fn authorize_urls_equal_connects_on_every_host() {
    each_golden(
        async |world: &World, mode: &Mode, app: &ConnectApp, golden: &str| {
            let at = world.to_vendor(&World::user("ada"), mode, "alice").await;
            let values = matches(golden, &at.url)?;
            if app.client == connector_defs::ConnectClient::Own {
                let installed = world.installed[&mode.profile.name]
                    .clients
                    .as_ref()
                    .map(|c| c.current.id.0.clone());
                if values.get("client_id") != installed.as_ref() {
                    return Err(format!(
                        "client_id {:?} is not the installed {installed:?}",
                        values.get("client_id")
                    ));
                }
            }
            if app.client == connector_defs::ConnectClient::Dcr
                && values.get("client_id").map(String::as_str) != Some(DCR_CLIENT)
            {
                return Err(format!(
                    "client_id {:?} is not the registered {DCR_CLIENT}",
                    values.get("client_id")
                ));
            }
            Ok(())
        },
    )
    .await;
}

/// What a vendor holds, alone: the authorize endpoint, `client_id` and
/// `redirect_uri`. This stays green when only the scopes or `resource`
/// drift (connector-mcp picks MCP scopes and `resource` from discovery, by
/// design; GAPS.md), which the test above reports.
#[tokio::test]
async fn the_parts_vendors_hold_equal_connects_on_every_host() {
    each_golden(
        async |world: &World, mode: &Mode, _app: &ConnectApp, golden: &str| {
            let at = world.to_vendor(&World::user("ada"), mode, "alice").await;
            let sent = at.url.as_str();
            let endpoint = |u: &str| {
                u.split_once('?')
                    .map(|(e, _)| e.to_owned())
                    .unwrap_or_default()
            };
            if !pattern(&endpoint(golden)).is_match(&endpoint(sent)) {
                return Err(format!(
                    "endpoint {} is not {}",
                    endpoint(sent),
                    endpoint(golden)
                ));
            }
            for key in ["redirect_uri", "client_id"] {
                let (want, got) = (
                    param(golden, key).unwrap_or_default(),
                    param(sent, key).unwrap_or_default(),
                );
                if !pattern(&want).is_match(&got) {
                    return Err(format!("{key} {got} is not {want}"));
                }
            }
            Ok(())
        },
    )
    .await;
}

/// The code exchange repeats the golden's `redirect_uri`, for every app
/// whose vendor the fake plays end to end: the own-client OAuth code
/// definitions (an MCP server's real token endpoint isn't played; the
/// testkit's own URL suite covers the MCP exchange).
#[tokio::test]
async fn the_code_exchange_repeats_the_redirect_uri_on_every_host() {
    each_golden(
        async |world: &World, mode: &Mode, _app: &ConnectApp, golden: &str| {
            let def = mode.resolved.as_ref().ok_or("no definition")?;
            if !matches!(def.connect, Some(ConnectDef::Oauth2Code { .. })) {
                return Ok(());
            }
            let at = world.to_vendor(&World::user("ada"), mode, "alice").await;
            let back = world
                .consent_at_vendor(
                    &at,
                    &Consent::Approve {
                        account: "alice".into(),
                    },
                )
                .map_err(|r| format!("the vendor refused: {r:?}"))?;
            let sent = world.vendor.requests().len();
            let screen = world.arrive(back).await;
            if !matches!(screen, Ok(Screen::Done { .. })) {
                return Err(format!("callback: {screen:?}"));
            }
            let redirect = world.vendor.requests()[sent..]
                .iter()
                .find_map(|s| {
                    let form: BTreeMap<String, String> =
                        url::form_urlencoded::parse(&s.body).into_owned().collect();
                    let json: BTreeMap<String, Value> =
                        serde_json::from_slice(&s.body).unwrap_or_default();
                    let grant = form.get("grant_type").cloned().or_else(|| {
                        json.get("grant_type")
                            .and_then(|v| v.as_str().map(str::to_owned))
                    });
                    (grant.as_deref() == Some("authorization_code")).then(|| {
                        form.get("redirect_uri").cloned().or_else(|| {
                            json.get("redirect_uri")
                                .and_then(|v| v.as_str().map(str::to_owned))
                        })
                    })
                })
                .ok_or("no code exchange")?;
            let want = param(golden, "redirect_uri");
            if redirect != want {
                return Err(format!(
                    "exchange redirect_uri {redirect:?} is not {want:?}"
                ));
            }
            let _ = query;
            Ok(())
        },
    )
    .await;
}

#[tokio::test]
async fn each_host_serves_connects_client_metadata_document() {
    for origin in ORIGINS {
        let world = World::new(SEED, origin, vec![]);
        let want = read(&dir(&[
            "fixtures",
            "authorize",
            host(origin),
            "client-metadata.json",
        ]));
        let served = world.service.client_metadata_document(host(origin), None);
        assert_eq!(
            served.map(|b| String::from_utf8_lossy(&b).into_owned()),
            Ok(want),
            "{origin}"
        );
    }
}

/// Dev as deployed: one deployment on `connect.dev.macro.com` that also
/// answers on `connect-dev.macro.com` for slack, serving each host its own
/// document.
#[tokio::test]
async fn dev_serves_both_hosts_their_own_client_metadata_document() {
    let all = defs();
    let slack = all
        .iter()
        .find(|d| d.id.0 == "slack")
        .expect("slack.yaml")
        .clone();
    let mode = modes::of_def("slack", slack, &all).unwrap_or_else(|e| panic!("{e}"));
    let world = World::with_aliases(
        SEED,
        DEV_ORIGIN,
        &[(LEGACY_DEV_ORIGIN, &["slack"])],
        vec![mode],
    );
    for origin in [DEV_ORIGIN, LEGACY_DEV_ORIGIN] {
        let want = read(&dir(&[
            "fixtures",
            "authorize",
            host(origin),
            "client-metadata.json",
        ]));
        let served = world.service.client_metadata_document(host(origin), None);
        assert_eq!(
            served.map(|b| String::from_utf8_lossy(&b).into_owned()),
            Ok(want),
            "{origin}"
        );
    }
}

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
