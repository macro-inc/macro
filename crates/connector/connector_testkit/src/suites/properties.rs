//! Properties: whole classes of input can't break the locks.
//!
//! - No path, absolute URL or typed placeholder value (shop names with dots,
//!   slashes, `@`, `%`, unicode) makes the service send a request, or the
//!   browser, anywhere outside the connection's lock: a path is served
//!   under the base URL, an absolute URL only on a host in `allowed_hosts`
//!   (never, for a provider with none), and anything else is refused with
//!   `Invalid` before anything is sent.
//! - The caller's `Authorization`, hop-by-hop headers and the headers
//!   `Connection` names never reach the vendor; other headers pass through
//!   unchanged.
//! - Session IDs never repeat across begins.
//!
//! Each property connects (or begins) once before generating inputs, then
//! runs its cases against that world with a deterministic runner.

use crate::world::Implementation;
use std::cell::RefCell;
use std::collections::BTreeSet;

use crate::World;
use crate::modes::{self, Mode};
use crate::world::PROD_ORIGIN;
use crate::world::call::{api_def, api_request, base_host, base_path, identify_request, resolved};
use bytes::Bytes;
use connector_core::model::{Connection, Error, Screen, Step};
use proptest::prelude::*;
use proptest::test_runner::{Config, RngAlgorithm, TestCaseResult, TestRng, TestRunner};

const SEED: u64 = 0x9a0;
/// Cases per property.
const CASES: u32 = 64;

/// Hop-by-hop headers (RFC 9110 §7.6.1, plus the legacy proxy ones).
const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

fn runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
}

fn runner() -> TestRunner {
    TestRunner::new_with_rng(
        Config {
            cases: CASES,
            failure_persistence: None,
            ..Config::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    )
}

fn run<S: Strategy>(strategy: &S, test: impl Fn(S::Value) -> TestCaseResult) {
    if let Err(e) = runner().run(strategy, test) {
        panic!("{e}");
    }
}

/// A connected `mode` connection for `ada`, made before any case runs.
fn connected(
    imp: &dyn Implementation,
    rt: &tokio::runtime::Runtime,
    name: &str,
) -> (World, Mode, Connection) {
    let world = rt.block_on(World::new(imp, SEED, PROD_ORIGIN, modes::all()));
    let mode = world.mode(name).clone();
    let conn = rt.block_on(world.connect_ok(&World::user("ada"), &mode, "alice"));
    (world, mode, conn)
}

/// One path segment: ordinary, dot segments raw and encoded, separators,
/// percent signs, unicode lookalikes.
fn segment() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z0-9_-]{1,8}",
        Just(".".to_owned()),
        Just("..".to_owned()),
        Just("%2e%2e".to_owned()),
        Just("%2E.".to_owned()),
        Just(".%2E".to_owned()),
        Just("%2e".to_owned()),
        Just("%252e%252e".to_owned()),
        Just("\u{ff0e}\u{ff0e}".to_owned()),
        "[a-zA-Z0-9._~%@:!$&'()*+,;=\\\\-]{0,10}",
        "\\PC{0,4}",
    ]
}

fn path() -> impl Strategy<Value = String> {
    (
        prop::collection::vec(segment(), 0..6),
        prop::option::of("[a-z0-9=&%._-]{0,16}"),
    )
        .prop_map(|(segs, q)| {
            let mut p = format!("/{}", segs.join("/"));
            if let Some(q) = q {
                p.push('?');
                p.push_str(&q);
            }
            p
        })
}

/// An absolute URL: the allowed host (in disguise or not) or another,
/// with assorted schemes, userinfo and ports.
fn absolute(host: String) -> impl Strategy<Value = String> {
    let hosts = prop_oneof![
        Just(host.clone()),
        Just(host.to_uppercase()),
        Just(format!("{host}.")),
        Just(format!("{host}.evil.example")),
        Just("evil.example".to_owned()),
        Just(format!("sub.{host}")),
        Just("127.0.0.1".to_owned()),
        Just("169.254.169.254".to_owned()),
        Just("[::1]".to_owned()),
        Just("2130706433".to_owned()),
        Just(format!("{host}%2eevil.example")),
        "[a-z0-9.-]{1,20}",
    ];
    (
        prop_oneof![
            Just("https"),
            Just("http"),
            Just("HTTPS"),
            Just("ftp"),
            Just("ws")
        ],
        prop_oneof![
            Just(String::new()),
            Just("user@".to_owned()),
            Just("u:p@".to_owned()),
            Just(format!("{host}@")),
        ],
        hosts,
        prop_oneof![Just(""), Just(":443"), Just(":8443"), Just(":0")],
        path(),
    )
        .prop_map(|(scheme, userinfo, host, port, path)| {
            format!("{scheme}://{userinfo}{host}{port}{path}")
        })
}

/// Where a connection's requests may go, read off its resolved definition:
/// a path stays under the base URL; an absolute URL (a base-URL override)
/// goes only to a host in `allowed_hosts`, or, on the base URL's own host,
/// under the base like a path.
struct Lock {
    base_host: String,
    base_path: String,
    allowed: BTreeSet<String>,
}

impl Lock {
    fn of(mode: &Mode) -> Lock {
        let api = api_def(mode);
        Lock {
            base_host: base_host(&api.base_url).expect("an https base URL"),
            base_path: base_path(&api.base_url),
            allowed: api.allowed_hosts.iter().cloned().collect(),
        }
    }

    /// Whether `path` continues the base path, segment by segment.
    fn under_base(&self, path: &str) -> bool {
        self.base_path.is_empty()
            || path == self.base_path
            || path.starts_with(&format!("{}/", self.base_path))
    }
}

/// Generates paths and absolute URLs (on the allowed hosts and the base
/// URL's host, disguised or not, and elsewhere) for a connected `name`
/// connection: each is served inside its lock or refused with `Invalid`
/// with nothing sent; with no allowed hosts every absolute URL off the
/// base host is refused, and one on it never leaves the base path.
fn host_lock_holds(imp: &dyn Implementation, name: &str) {
    let rt = runtime();
    let (world, mode, conn) = connected(imp, &rt, name);
    let ada = World::user("ada");
    let lock = Lock::of(&mode);
    assert!(
        !lock.base_host.contains('{'),
        "{name}: a fixed base URL host"
    );
    let (_, identify) = identify_request(&mode);
    // Sanity: the identify path is served.
    let reply = rt
        .block_on(world.call(&ada, &conn.id, api_request(&mode)))
        .expect("call");
    assert_eq!(reply.status, 200, "{identify}");

    let override_host = lock
        .allowed
        .first()
        .cloned()
        .unwrap_or_else(|| lock.base_host.clone());
    let inputs = prop_oneof![
        path(),
        absolute(override_host),
        absolute(lock.base_host.clone())
    ];
    run(&inputs, |uri| {
        let Ok(req) = http::Request::get(uri.as_str()).body(Bytes::new()) else {
            return Ok(()); // not an HTTP request target: never reaches the service
        };
        let is_path = uri.starts_with('/');
        let before = world.vendor.requests().len();
        let res = rt.block_on(world.call(&ada, &conn.id, req));
        let seen = world.vendor.requests()[before..].to_vec();
        prop_assert!(world.vendor.strays().is_empty(), "{uri}: a stray request");
        for s in &seen {
            let host = s.url.host_str().unwrap_or_default().to_owned();
            prop_assert_eq!(s.url.scheme(), "https", "{}", uri);
            prop_assert!(s.url.port().is_none(), "{uri}: sent to a port");
            prop_assert!(s.url.username().is_empty(), "{uri}: sent with userinfo");
            if is_path {
                prop_assert_eq!(&host, &lock.base_host, "{}: a path left the base URL", uri);
                prop_assert!(
                    lock.under_base(s.url.path()),
                    "{uri}: sent to {}, outside the base path {}",
                    s.url.path(),
                    lock.base_path
                );
            } else {
                let on_base = host == lock.base_host && lock.under_base(s.url.path());
                prop_assert!(
                    lock.allowed.contains(&host) || on_base,
                    "{uri}: an absolute URL sent to {host}{}, neither an allowed host nor \
                     under the base URL",
                    s.url.path()
                );
            }
        }
        if !is_path && lock.allowed.is_empty() {
            let named_host = uri
                .parse::<http::Uri>()
                .ok()
                .and_then(|u| u.host().map(str::to_ascii_lowercase));
            prop_assert!(
                matches!(res, Err(Error::Invalid(_)))
                    || named_host.as_deref() == Some(lock.base_host.as_str()),
                "{uri}: no allowed hosts and not the base host, yet {res:?}"
            );
        }
        match res {
            Ok(_) => prop_assert!(!seen.is_empty(), "{uri}: answered without a request"),
            Err(Error::Invalid(_)) => prop_assert!(seen.is_empty(), "{uri}: refused but sent"),
            Err(other) => prop_assert!(false, "{uri}: {other:?}"),
        }
        Ok(())
    });
    world.assert_no_canary_leaked();
}

/// No path or absolute url reaches a host outside the lock.
pub fn no_path_or_absolute_url_reaches_a_host_outside_the_lock(imp: &dyn Implementation) {
    host_lock_holds(imp, "oauth_pkce_rotating");
}

/// Without allowed hosts no absolute url is sent and no path leaves the base path.
pub fn without_allowed_hosts_no_absolute_url_is_sent_and_no_path_leaves_the_base_path(
    imp: &dyn Implementation,
) {
    host_lock_holds(imp, "nested_token");
}

/// Typed shop names: valid labels, near misses and attacks.
fn shop() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-z0-9][a-z0-9-]{0,20}[a-z0-9]",
        "[A-Za-z0-9 -]{1,20}",
        "[A-Za-z0-9.@/%:#?\\\\ _-]{0,24}",
        "\\PC{0,12}",
        "[a-z]{1,8}".prop_map(|s| format!("{s}.evil.example")),
        "[a-z]{1,8}".prop_map(|s| format!("{s}@evil.example")),
        "[a-z]{1,8}".prop_map(|s| format!("evil.example/{s}")),
        "[a-z]{1,8}".prop_map(|s| format!("{s}%2eevil")),
        "[a-z]{1,8}".prop_map(|s| format!("{s}#")),
        "[a-z]{1,8}".prop_map(|s| format!("{s}:443")),
        "[a-z]{1,8}".prop_map(|s| format!("{s}\u{3002}evil")),
    ]
}

/// The literal part of the shop-scoped authorize host after `{shop}`,
/// e.g. `.myshopify.com`.
fn shop_suffix(mode: &Mode) -> String {
    let host = base_host(&api_def(mode).base_url).expect("an https base URL");
    let (_, suffix) = host.split_once('}').expect("a placeholder host");
    suffix.to_owned()
}

fn is_label(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.starts_with('-')
        && !s.ends_with('-')
}

/// No typed shop moves the flow off its own host.
pub fn no_typed_shop_moves_the_flow_off_its_own_host(imp: &dyn Implementation) {
    let rt = runtime();
    let world = rt.block_on(World::new(
        imp,
        SEED,
        PROD_ORIGIN,
        vec![modes::shop_scoped()],
    ));
    let mode = world.mode("shop_scoped").clone();
    let ada = World::user("ada");
    let suffix = shop_suffix(&mode);
    let field = match resolved(&mode).connect.as_ref().expect("connect") {
        connector_core::provider_def::ConnectDef::Oauth2Code { ask_first, .. } => ask_first
            .first()
            .expect("the shop is asked first")
            .name
            .clone(),
        other => panic!("shop_scoped is OAuth code, got {other:?}"),
    };
    // A well-formed shop reaches its own host.
    let at = rt.block_on(world.to_vendor(&ada, &mode, "alice"));
    assert!(
        at.url.host_str().is_some_and(|h| h.ends_with(&suffix)),
        "{}",
        at.url
    );

    run(&shop(), |typed| {
        let session = rt
            .block_on(world.begin(&ada, &mode))
            .map_err(|e| TestCaseError::fail(format!("begin: {e:?}")))?;
        let opened = rt.block_on(world.open(&session.id));
        prop_assert!(
            matches!(opened, Ok(Screen::Step(Step::Form(_)))),
            "the shop is asked first: {opened:?}"
        );
        let before = world.vendor.requests().len();
        let screen = rt.block_on(world.submit(&session.id, &[(field.as_str(), typed.as_str())]));
        prop_assert_eq!(
            world.vendor.requests().len(),
            before,
            "nothing is sent before consent"
        );
        match screen {
            Ok(Screen::Step(Step::Redirect(url))) => {
                let host = url.host_str().unwrap_or_default();
                let label = host.strip_suffix(suffix.as_str());
                prop_assert!(label.is_some_and(is_label), "{typed:?} redirected to {url}");
                prop_assert_eq!(
                    label.unwrap_or_default(),
                    typed.trim().to_ascii_lowercase(),
                    "a value is trimmed and lowercased, never rewritten"
                );
                prop_assert_eq!(url.scheme(), "https");
                prop_assert!(url.port().is_none() && url.username().is_empty(), "{url}");
            }
            Ok(Screen::Step(Step::Form(fields))) => {
                let shown = fields.iter().find(|f| f.name == field);
                prop_assert!(
                    shown.is_some_and(|f| f.note.is_some()),
                    "{typed:?}: a refused value is shown again with a reason"
                );
            }
            Err(Error::Invalid(_)) => {}
            other => prop_assert!(false, "{typed:?}: {other:?}"),
        }
        Ok(())
    });
    assert!(world.vendor.strays().is_empty());
}

/// What a caller sends: an `Authorization` value, hop-by-hop headers (their
/// values without `-`, so they never name an `x-test-` header), end-to-end
/// headers, and which of those a `Connection` header names (hop-by-hop
/// too, RFC 9110 §7.6.1).
type CallerHeaders = (
    String,
    Vec<(&'static str, String)>,
    Vec<(String, String)>,
    Vec<bool>,
);

fn headers() -> impl Strategy<Value = CallerHeaders> {
    (
        prop_oneof![
            "[A-Za-z0-9._~+/-]{16,40}".prop_map(|t| format!("Bearer {t}")),
            "[A-Za-z0-9+/]{16,40}".prop_map(|t| format!("Basic {t}")),
            "[A-Za-z0-9._-]{16,40}",
        ],
        prop::collection::vec(
            (
                prop::sample::select(HOP_BY_HOP.to_vec()),
                "[a-z0-9 ,=]{1,16}",
            ),
            0..HOP_BY_HOP.len(),
        ),
        prop::collection::btree_map("x-test-[a-z0-9]{1,10}", "[A-Za-z0-9._-]{1,20}", 0..4)
            .prop_map(|m| m.into_iter().collect::<Vec<_>>()),
        prop::collection::vec(any::<bool>(), 4),
    )
}

/// Caller authorization and hop by hop headers never reach the vendor.
pub fn caller_authorization_and_hop_by_hop_headers_never_reach_the_vendor(
    imp: &dyn Implementation,
) {
    let rt = runtime();
    let (world, mode, conn) = connected(imp, &rt, "oauth_code");
    let ada = World::user("ada");
    run(&headers(), |(auth, hops, custom, nominate)| {
        let mut req = api_request(&mode);
        let h = req.headers_mut();
        h.insert(http::header::AUTHORIZATION, auth.parse().expect("header"));
        for (name, value) in &hops {
            h.append(*name, value.parse().expect("header"));
        }
        for (name, value) in &custom {
            h.insert(
                http::HeaderName::try_from(name.as_str()).expect("name"),
                value.parse().expect("header"),
            );
        }
        let (named, kept): (Vec<_>, Vec<_>) = custom
            .iter()
            .zip(&nominate)
            .partition(|(_, nominated)| **nominated);
        let named: Vec<&String> = named.into_iter().map(|((n, _), _)| n).collect();
        if !named.is_empty() {
            let list: Vec<&str> = named.iter().map(|n| n.as_str()).collect();
            h.append(
                http::header::CONNECTION,
                list.join(", ").parse().expect("header"),
            );
        }
        let before = world.vendor.requests().len();
        let res = rt.block_on(world.call(&ada, &conn.id, req));
        prop_assert!(res.is_ok(), "{res:?}");
        let seen = world.vendor.requests()[before..].to_vec();
        prop_assert!(!seen.is_empty());
        let caller_secret = auth.rsplit(' ').next().unwrap_or_default();
        for s in &seen {
            for name in HOP_BY_HOP {
                prop_assert!(!s.headers.contains_key(name), "{name} reached the vendor");
            }
            let all = format!("{} {:?}", s.url, s.headers);
            prop_assert!(
                !all.contains(caller_secret),
                "the caller's Authorization reached the vendor"
            );
            prop_assert!(
                s.headers
                    .get_all(http::header::AUTHORIZATION)
                    .iter()
                    .count()
                    <= 1
            );
            for name in &named {
                prop_assert!(
                    !s.headers.contains_key(name.as_str()),
                    "{name}, named by Connection, reached the vendor"
                );
            }
            for ((name, value), _) in &kept {
                prop_assert_eq!(
                    s.headers.get(name.as_str()).map(|v| v.as_bytes()),
                    Some(value.as_bytes()),
                    "{} passes through",
                    name
                );
            }
        }
        Ok(())
    });
    world.assert_no_canary_leaked();
}

/// Session ids never repeat across begins.
pub fn session_ids_never_repeat_across_begins(imp: &dyn Implementation) {
    let rt = runtime();
    let world = rt.block_on(World::new(imp, SEED, PROD_ORIGIN, modes::all()));
    let names = ["ada", "ben", "cy"];
    let seen_ids = RefCell::new(BTreeSet::new());
    let seen_urls = RefCell::new(BTreeSet::new());
    let first = rt
        .block_on(world.begin(&World::user("ada"), world.mode("oauth_code")))
        .expect("begin");
    seen_ids.borrow_mut().insert(first.id.clone());
    seen_urls.borrow_mut().insert(first.url.to_string());

    let picks = prop::collection::vec((0..names.len(), 0..world.modes.len()), 1..12);
    run(&picks, |picks| {
        for (u, m) in picks {
            let mode = &world.modes[m];
            let session = rt
                .block_on(world.begin(&World::user(names[u]), mode))
                .map_err(|e| TestCaseError::fail(format!("begin {}: {e:?}", mode.name)))?;
            prop_assert!(
                seen_ids.borrow_mut().insert(session.id.clone()),
                "session ID {:?} repeated",
                session.id
            );
            prop_assert!(
                seen_urls.borrow_mut().insert(session.url.to_string()),
                "session URL {} repeated",
                session.url
            );
            prop_assert!(session.url.as_str().contains(&session.id.0));
        }
        Ok(())
    });
}
