//! Fuzzing of Connect's OAuth code against mock vendors. See connect/docs/testing.md.
//!
//! Each test is one target, named for the invariant it holds Connect to. A
//! target draws its inputs from a seeded generator, so a run is reproducible:
//! `CONNECT_FUZZ_SEED` picks the seed (a fixed default keeps PR CI
//! deterministic) and `CONNECT_FUZZ_ITERS` the number of inputs per target.
//! Iteration `i` of seed `s` is iteration 0 of seed `s + i`, so a failure
//! prints the one command that replays just its input.
//!
//! The vendor is wiremock on 127.0.0.1, and so is the "trap", a second origin
//! that stands for anywhere Connect must not go. Hosts that aren't loopback
//! appear only in documents and URLs Connect is never asked to fetch, and end
//! in `.invalid`.
//!
//! Bugs the fuzzers found are pinned at the bottom by tests named for the
//! behaviour Connect has since they were fixed.

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeSet, HashMap},
    panic::AssertUnwindSafe,
    sync::{Arc, Mutex},
    time::Duration,
};

use axum::{
    body::Body,
    http::{Method, Request, StatusCode, Uri, header},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{NaiveDate, Utc};
use connect_registry::{Access, App, AppId, ClientRegistration, Status};
use futures::FutureExt as _;
use http_body_util::BodyExt as _;
use rand::{
    Rng as _, SeedableRng as _,
    rngs::StdRng,
    seq::{IndexedRandom as _, SliceRandom as _},
};
use serde_json::{Value, json};
use tower::ServiceExt as _;
use url::{Url, form_urlencoded};
use uuid::Uuid;
use wiremock::{Mock, MockServer, Respond, ResponseTemplate, matchers::any};

use crate::{
    AppState,
    domain::{
        Grant, GrantCipher, Repository as _, Service,
        oauth::{
            Client, OAuthProvider as _, OAuthRepository as _, OAuthService, RefreshError,
            validate_origin,
        },
    },
    outbound::{EnvelopeCipher, LocalKeyWrapper, PostgresRepository, oauth::VendorOAuth},
    router,
    test_support::TestDatabase,
};

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

const DEFAULT_SEED: u64 = 0x00C0_44EC_7F02_2026;

/// Fails the current fuzz case with a message, like `assert!` without the
/// panic: a panic is reserved for Connect's own.
macro_rules! ensure {
    ($condition:expr, $($message:tt)+) => {
        if !$condition {
            return Err(format!($($message)+));
        }
    };
}

fn env_u64(name: &str) -> Option<u64> {
    #[expect(
        clippy::disallowed_methods,
        reason = "the fuzz seed and iteration count come from the test runner's environment"
    )]
    let value = std::env::var(name).ok()?;
    Some(
        value
            .parse()
            .unwrap_or_else(|_| panic!("{name} must be an unsigned integer, got {value:?}")),
    )
}

/// Runs `check` over generated cases. A case fails by returning `Err` or by
/// panicking; either way the panic out of here carries the seed, the
/// iteration, the input, and the command that replays it.
///
/// Returns whether this was the default run, seed and count both. Its cases
/// are always the same, so a target can insist on what they cover.
async fn fuzz<C: std::fmt::Debug>(
    target: &str,
    default_iterations: u64,
    generate: impl Fn(&mut StdRng) -> C,
    check: impl AsyncFn(&C) -> Result<(), String>,
) -> bool {
    let (seed, iterations) = (env_u64("CONNECT_FUZZ_SEED"), env_u64("CONNECT_FUZZ_ITERS"));
    let default_run = seed.is_none() && iterations.is_none();
    let seed = seed.unwrap_or(DEFAULT_SEED);
    let iterations = iterations.unwrap_or(default_iterations);
    for iteration in 0..iterations {
        let case_seed = seed.wrapping_add(iteration);
        let case = generate(&mut StdRng::seed_from_u64(case_seed));
        let failure = match AssertUnwindSafe(check(&case)).catch_unwind().await {
            Ok(Ok(())) => continue,
            Ok(Err(failure)) => failure,
            Err(panic) => format!(
                "panicked: {}",
                panic
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| panic.downcast_ref::<&str>().copied())
                    .unwrap_or("(no message)")
            ),
        };
        panic!(
            "fuzz target `{target}` failed on iteration {iteration} of seed {seed}\n\
             replay: CONNECT_FUZZ_SEED={case_seed} CONNECT_FUZZ_ITERS=1 \
             cargo nextest run -p connect_service {target}\n\
             failure: {}\n\
             input: {}",
            clip(&failure),
            describe(&case)
        );
    }
    default_run
}

/// A case's debug form with every over-long line cut short, so one megabyte
/// string doesn't bury the rest of the input.
fn describe(case: &impl std::fmt::Debug) -> String {
    clip(&format!("{case:#?}"))
}

fn clip(text: &str) -> String {
    const LIMIT: usize = 400;
    text.lines()
        .map(|line| {
            if line.chars().count() > LIMIT {
                let head: String = line.chars().take(LIMIT).collect();
                format!("{head}… ({} bytes in all)", line.len())
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Shrinks a failing input: drops ever smaller chunks for as long as the
/// failure holds, within `budget` tries.
async fn shrink<T: Clone>(
    input: &[T],
    mut budget: u32,
    still_fails: impl AsyncFn(&[T]) -> bool,
) -> Vec<T> {
    let mut current = input.to_vec();
    let mut chunk = current.len().div_ceil(2).max(1);
    loop {
        let mut start = 0;
        while start < current.len() && budget > 0 {
            budget -= 1;
            let end = (start + chunk).min(current.len());
            let mut candidate = current[..start].to_vec();
            candidate.extend_from_slice(&current[end..]);
            if still_fails(&candidate).await {
                current = candidate;
            } else {
                start = end;
            }
        }
        if chunk == 1 || budget == 0 {
            return current;
        }
        chunk = chunk.div_ceil(2);
    }
}

// ---------------------------------------------------------------------------
// Generators
// ---------------------------------------------------------------------------

fn pick<'a, T>(rng: &mut StdRng, items: &'a [T]) -> &'a T {
    items.choose(rng).expect("a non-empty list")
}

const HTML: &str = "<script>alert(1)</script>";

fn random_text(rng: &mut StdRng) -> String {
    const ALPHABET: &[char] = &[
        'a', 'b', 'z', 'A', 'Z', '0', '9', '-', '_', '.', '~', ' ', '+', '%', '&', '=', '?', '#',
        '/', '\\', ':', '@', '"', '\'', '<', '>', ';', ',', '\t', '\n', '\r', '\0', 'é', 'ß', '日',
        '🧨', '\u{202e}', '\u{feff}', '\u{a0}',
    ];
    (0..rng.random_range(1..40))
        .map(|_| *pick(rng, ALPHABET))
        .collect()
}

/// A string picked to break something: injection payloads, encodings that
/// decode twice, control bytes, text far longer than anything real.
fn hostile_text(rng: &mut StdRng) -> String {
    match rng.random_range(0..20) {
        0 => String::new(),
        1 => " ".into(),
        2 => "\0".into(),
        3 => "before\0after".into(),
        4 => HTML.into(),
        5 => "\"><img src=x onerror=alert(1)>".into(),
        6 => "'; DROP TABLE oauth_states; --".into(),
        7 => "\r\nSet-Cookie: session=evil".into(),
        8 => "%00".into(),
        9 => "%zz%".into(),
        10 => "..%2f..%2fetc%2fpasswd".into(),
        11 => "\u{202e}gnp.exe".into(),
        12 => "𝕬𝖉𝖒𝖎𝖓 ünïcödé 日本語 🧨".into(),
        13 => "A".repeat(rng.random_range(1_000..20_000)),
        14 => "é".repeat(rng.random_range(500..5_000)),
        15 => "&state=x&code=y#fragment".into(),
        16 => "{{7*7}}${7*7}".into(),
        17 => "null".into(),
        18 => "https://evil.invalid/".into(),
        _ => random_text(rng),
    }
}

/// One edit of a well-formed string, the way a tampering client would make it.
fn mutate_text(rng: &mut StdRng, text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let at = rng.random_range(0..=chars.len());
    let (head, tail) = chars.split_at(at);
    let (head, tail): (String, String) = (head.iter().collect(), tail.iter().collect());
    match rng.random_range(0..8) {
        0 => head,
        1 => tail,
        2 => format!("{head}{}{tail}", random_text(rng)),
        3 => format!("{head}\0{tail}"),
        4 => format!(" {text} "),
        5 => text.to_uppercase(),
        6 => format!("{text}{text}"),
        _ => format!("{head}{}", tail.chars().skip(1).collect::<String>()),
    }
}

/// Bytes printed as the text they mostly are.
#[derive(Clone, PartialEq)]
struct Bytes(Vec<u8>);

impl std::fmt::Debug for Bytes {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{:?}", String::from_utf8_lossy(&self.0))
    }
}

/// What a vendor endpoint answers, byte for byte.
#[derive(Clone, Debug)]
struct VendorResponse {
    status: u16,
    content_type: Option<&'static str>,
    body: Bytes,
    /// A `Location` at the trap, for a vendor that answers with a redirect.
    points_at_trap: bool,
    delay: Duration,
}

impl VendorResponse {
    fn json(status: u16, body: &Value) -> Self {
        Self {
            status,
            content_type: Some("application/json"),
            body: Bytes(body.to_string().into_bytes()),
            points_at_trap: false,
            delay: Duration::ZERO,
        }
    }

    fn template(&self, trap: &str) -> ResponseTemplate {
        let template = ResponseTemplate::new(self.status).set_delay(self.delay);
        let template = match self.content_type {
            Some(content_type) => template.set_body_raw(self.body.0.clone(), content_type),
            None => template.set_body_bytes(self.body.0.clone()),
        };
        if self.points_at_trap {
            template.insert_header("location", format!("{trap}/redirected").as_str())
        } else {
            template
        }
    }
}

/// The members of a JSON object in order, duplicates and all: `Value` keeps
/// neither, and both matter to a parser under test.
type Members = Vec<(String, Value)>;

fn json_object(members: &Members) -> String {
    let members: Vec<String> = members
        .iter()
        .map(|(name, value)| format!("{}:{value}", Value::from(name.as_str())))
        .collect();
    format!("{{{}}}", members.join(","))
}

/// Synthetic tokens for one case. Everything secret in a case carries its
/// tag, so one search of a log or a redirect finds any of it.
#[derive(Clone, Debug)]
struct Tokens {
    tag: String,
}

impl Tokens {
    fn new(rng: &mut StdRng) -> Self {
        Self {
            tag: format!("{:016x}", rng.random::<u64>()),
        }
    }

    fn access(&self, step: usize) -> String {
        format!("mock-at-{}-{step}", self.tag)
    }

    fn refresh(&self, step: usize) -> String {
        format!("mock-rt-{}-{step}", self.tag)
    }

    fn code(&self) -> String {
        format!("mock-code-{}", self.tag)
    }
}

fn token_members(access: &str, refresh: Option<&str>, expires_in: Option<i64>) -> Members {
    let mut members = vec![
        ("access_token".to_owned(), json!(access)),
        ("token_type".to_owned(), json!("Bearer")),
    ];
    if let Some(expires_in) = expires_in {
        members.push(("expires_in".to_owned(), json!(expires_in)));
    }
    if let Some(refresh) = refresh {
        members.push(("refresh_token".to_owned(), json!(refresh)));
    }
    members.push(("scope".to_owned(), json!("read")));
    members
}

/// The token endpoint's plain, honest answer.
fn grant_response(access: &str, refresh: Option<&str>, expires_in: Option<i64>) -> VendorResponse {
    let members = token_members(access, refresh, expires_in);
    VendorResponse::json(200, &Value::Object(members.into_iter().collect()))
}

fn wrong_type(rng: &mut StdRng) -> Value {
    match rng.random_range(0..9) {
        0 => Value::Null,
        1 => json!(true),
        2 => json!(0),
        3 => json!(-1),
        4 => json!(1.5),
        5 => json!([]),
        6 => json!({}),
        7 => json!(["mock-nested"]),
        _ => json!({"value": {"value": {"value": "mock-nested"}}}),
    }
}

/// One way real and broken vendors bend a token response.
fn mutate_token_members(rng: &mut StdRng, members: &mut Members) {
    let set = |members: &mut Members, name: &str, value: Value| match members
        .iter_mut()
        .find(|(member, _)| member == name)
    {
        Some(member) => member.1 = value,
        None => members.push((name.to_owned(), value)),
    };
    match rng.random_range(0..15) {
        0 if !members.is_empty() => {
            members.remove(rng.random_range(0..members.len()));
        }
        1 if !members.is_empty() => {
            let at = rng.random_range(0..members.len());
            members[at].1 = wrong_type(rng);
        }
        // Airtable documents the trailing space; the rest are other vendors' spellings.
        2 => {
            let token_type = *pick(
                rng,
                &[
                    "Bearer ",
                    "bearer",
                    "BEARER",
                    " Bearer",
                    "mac",
                    "DPoP",
                    "",
                    "Bearer\n",
                    "N_A",
                    "bearer token",
                ],
            );
            set(members, "token_type", json!(token_type));
        }
        3 => {
            let expires_in = match rng.random_range(0..12) {
                0 => json!(0),
                1 => json!(-1),
                2 => json!(i64::MAX),
                3 => json!(u64::MAX),
                4 => json!(3600.5),
                5 => json!(3600.0),
                6 => json!("3600"),
                7 => json!(1e30),
                8 => json!(true),
                9 => Value::Null,
                10 => json!([3600]),
                _ => json!(rng.random_range(600..10_000_000_i64)),
            };
            set(members, "expires_in", expires_in);
        }
        4 => {
            let scope = match rng.random_range(0..10) {
                0 => json!("read,write"),
                1 => json!("read  write"),
                2 => json!("read\twrite\nadmin"),
                3 => json!(""),
                4 => json!(" "),
                5 => json!(["read", "write"]),
                6 => json!("scope ".repeat(20_000)),
                7 => json!("rëad wríte"),
                8 => Value::Null,
                _ => json!("read write admin:org"),
            };
            set(members, "scope", scope);
        }
        5 if !members.is_empty() => {
            let mut member = pick(rng, members).clone();
            if rng.random_bool(0.5) {
                member.1 = json!("mock-duplicate");
            }
            members.insert(rng.random_range(0..=members.len()), member);
        }
        // Slack's nested user grant, Google's ID token, Airtable's refresh lifetime.
        6 => {
            members.push((
                "authed_user".to_owned(),
                json!({"id": "U0", "access_token": "mock-at-nested"}),
            ));
            members.push(("id_token".to_owned(), json!("mock.id.token")));
            members.push(("refresh_expires_in".to_owned(), json!(5_184_000)));
            members.push(("ok".to_owned(), json!(true)));
        }
        7 => {
            let access = match rng.random_range(0..7) {
                0 => String::new(),
                1 => " ".into(),
                2 => "mock at".into(),
                3 => "mock-ät".into(),
                4 => "mock\0at".into(),
                5 => format!("mock-at-{}", "a".repeat(100_000)),
                _ => HTML.into(),
            };
            set(members, "access_token", json!(access));
        }
        8 => {
            let refresh = match rng.random_range(0..5) {
                0 => json!(""),
                1 => Value::Null,
                2 => json!(12345),
                3 => json!(format!("mock-rt-{}", "r".repeat(100_000))),
                _ => json!("mock rt"),
            };
            set(members, "refresh_token", refresh);
        }
        // Slack answers a failed grant with 200 and `ok: false`.
        9 => {
            *members = vec![
                ("ok".to_owned(), json!(false)),
                ("error".to_owned(), json!("invalid_refresh_token")),
            ];
        }
        // GitHub's OAuth app flow answers a failed grant with 200 and `error`.
        10 => {
            *members = vec![
                ("error".to_owned(), json!("bad_verification_code")),
                (
                    "error_description".to_owned(),
                    json!("The code passed is incorrect or expired."),
                ),
            ];
        }
        11 => members.push(("error".to_owned(), json!("invalid_grant"))),
        12 if !members.is_empty() => {
            let at = rng.random_range(0..members.len());
            members[at].0 = match rng.random_range(0..3) {
                0 => members[at].0.to_uppercase(),
                1 => members[at].0.replace('_', ""),
                _ => format!("{} ", members[at].0),
            };
        }
        13 => {
            for (name, value) in members.iter_mut() {
                if name != "access_token" {
                    *value = Value::Null;
                }
            }
        }
        _ => members.push((random_text(rng), json!(hostile_text(rng)))),
    }
}

/// The bytes a vendor might put around or instead of the JSON object.
fn encode_token_body(rng: &mut StdRng, members: &Members) -> Vec<u8> {
    let json = json_object(members);
    match rng.random_range(0..40) {
        // GitHub answers form-encoded unless asked for JSON.
        0 | 1 => form_urlencoded::Serializer::new(String::new())
            .extend_pairs(members.iter().map(|(name, value)| {
                let value = value
                    .as_str()
                    .map_or_else(|| value.to_string(), str::to_owned);
                (name.clone(), value)
            }))
            .finish()
            .into_bytes(),
        2 | 3 => {
            let cut = rng.random_range(0..json.len());
            json.as_bytes()[..cut].to_vec()
        }
        4 => format!("{json}{}", pick(rng, &["}", "{}", "garbage", "\0", ","])).into_bytes(),
        5 => format!("\u{feff}{json}").into_bytes(),
        6 => format!("[{json}]").into_bytes(),
        7 => Value::from(json).to_string().into_bytes(),
        8 => Vec::new(),
        9 => (0..rng.random_range(1..200))
            .map(|_| rng.random())
            .collect(),
        10 => {
            let depth = *pick(rng, &[100_usize, 200, 5_000]);
            let nested = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
            format!("{{\"nested\":{nested},{}", &json[1..]).into_bytes()
        }
        11 => format!(" \r\n\t{json}\n\n").into_bytes(),
        12 => format!("{{\"padding\":\"{}\",{}", "p".repeat(2_000_000), &json[1..]).into_bytes(),
        13 => b"<html><body><h1>502 Bad Gateway</h1></body></html>".to_vec(),
        14 => b"null".to_vec(),
        _ => json.into_bytes(),
    }
}

const CONTENT_TYPES: &[Option<&str>] = &[
    Some("application/json; charset=utf-8"),
    Some("application/json;charset=UTF-8"),
    Some("text/plain"),
    Some("text/html; charset=utf-8"),
    Some("application/x-www-form-urlencoded"),
    Some("text/javascript"),
    Some("application/octet-stream"),
    None,
];

/// A token endpoint's answer to a grant it honours, usually bent somehow.
fn token_response(rng: &mut StdRng, access: &str, refresh: &str) -> VendorResponse {
    let refresh = rng.random_bool(0.8).then_some(refresh);
    let expires_in = rng.random_bool(0.7).then_some(3600);
    let mut members = token_members(access, refresh, expires_in);
    let pristine = rng.random_bool(0.2);
    if !pristine {
        for _ in 0..rng.random_range(1..=3) {
            mutate_token_members(rng, &mut members);
        }
    }
    let body = if pristine {
        json_object(&members).into_bytes()
    } else {
        encode_token_body(rng, &members)
    };
    let status = if pristine || rng.random_bool(0.85) {
        200
    } else {
        *pick(
            rng,
            &[
                201, 202, 204, 301, 302, 307, 400, 401, 403, 404, 429, 500, 502, 503,
            ],
        )
    };
    VendorResponse {
        status,
        content_type: if pristine || rng.random_bool(0.7) {
            Some("application/json")
        } else {
            *pick(rng, CONTENT_TYPES)
        },
        body: Bytes(body),
        points_at_trap: (300..400).contains(&status),
        delay: Duration::ZERO,
    }
}

const OAUTH_ERRORS: &[&str] = &[
    "invalid_grant",
    "invalid_client",
    "invalid_request",
    "unauthorized_client",
    "unsupported_grant_type",
    "invalid_scope",
    "server_error",
    "temporarily_unavailable",
    "INVALID_GRANT",
    "invalid_grant ",
    "invalid_refresh_token",
    "",
];

/// A token endpoint's answer to a grant it refuses, or can't serve.
fn error_response(rng: &mut StdRng) -> VendorResponse {
    let code = *pick(rng, OAUTH_ERRORS);
    let mut members: Members = vec![("error".to_owned(), json!(code))];
    if rng.random_bool(0.5) {
        members.push(("error_description".to_owned(), json!(hostile_text(rng))));
    }
    match rng.random_range(0..10) {
        0 => members[0].1 = wrong_type(rng),
        1 => members.push(("error".to_owned(), json!("invalid_grant"))),
        2 => {
            members.remove(0);
        }
        3 => members.insert(0, ("ok".to_owned(), json!(false))),
        _ => {}
    }
    let body = match rng.random_range(0..12) {
        0 => format!("error={code}").into_bytes(),
        1 => b"<html><body>Service Unavailable</body></html>".to_vec(),
        2 => Vec::new(),
        3 => format!("[{}]", json_object(&members)).into_bytes(),
        _ => json_object(&members).into_bytes(),
    };
    VendorResponse {
        status: *pick(
            rng,
            &[400, 400, 400, 401, 403, 404, 409, 429, 500, 502, 503],
        ),
        content_type: if rng.random_bool(0.8) {
            Some("application/json")
        } else {
            *pick(rng, CONTENT_TYPES)
        },
        body: Bytes(body),
        points_at_trap: false,
        delay: Duration::ZERO,
    }
}

// ---------------------------------------------------------------------------
// Reference: RFC 6749 sections 5.1 and 5.2, as a compliant client reads them
// ---------------------------------------------------------------------------

/// The members of a token response RFC 6749 gives a meaning to.
const TOKEN_MEMBERS: &[&str] = &[
    "access_token",
    "token_type",
    "expires_in",
    "refresh_token",
    "scope",
    "error",
];

/// Those members of a JSON object, in order, duplicates kept.
struct MembersInOrder(Members);

impl<'de> serde::Deserialize<'de> for MembersInOrder {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = MembersInOrder;

            fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                formatter.write_str("a JSON object")
            }

            fn visit_map<A: serde::de::MapAccess<'de>>(
                self,
                mut map: A,
            ) -> Result<Self::Value, A::Error> {
                let mut members = Vec::new();
                while let Some(name) = map.next_key::<String>()? {
                    // A client ignores the members it doesn't know (5.1),
                    // however large or deep.
                    if TOKEN_MEMBERS.contains(&name.as_str()) {
                        members.push((name, map.next_value()?));
                    } else {
                        map.next_value::<serde::de::IgnoredAny>()?;
                    }
                }
                Ok(MembersInOrder(members))
            }
        }
        deserializer.deserialize_map(Visitor)
    }
}

/// The rule of RFC 6749 a token response breaks.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Rule {
    /// 5.1: a grant comes with a success status.
    Status,
    /// 5.1: the parameters are the members of one JSON object.
    NotAJsonObject,
    /// 5.1: `access_token` is REQUIRED.
    AccessTokenMissing,
    AccessTokenNotAString,
    /// A.12: `access_token` is one or more visible characters.
    AccessTokenEmpty,
    AccessTokenCharset,
    /// 5.1: `token_type` is REQUIRED.
    TokenTypeMissing,
    TokenTypeNotAString,
    /// 7.1: a client must not use a token whose type it doesn't understand.
    TokenTypeUnknown,
    /// 5.1: numbers are JSON numbers.
    ExpiresInNotANumber,
    RefreshTokenNotAString,
    ScopeNotAString,
}

#[derive(Debug, PartialEq)]
struct ReferenceGrant {
    access_token: String,
    refresh_token: Option<String>,
    expires_in: Option<u64>,
    /// `None` when the vendor left `scope` out: the scope is what was asked.
    scopes: Option<Vec<String>>,
}

#[derive(Debug, PartialEq)]
enum Verdict {
    /// A compliant client accepts the response, and reads this grant.
    Accept(ReferenceGrant),
    /// A compliant client refuses it.
    Reject(Rule),
    /// The RFC doesn't settle it, so neither answer is a disagreement.
    Unspecified(&'static str),
}

/// `VSCHAR`, RFC 6749 appendix A.
fn visible(text: &str) -> bool {
    text.bytes().all(|byte| (0x20..=0x7e).contains(&byte))
}

/// What RFC 6749 section 5.1 makes of a token endpoint's answer to a grant.
fn reference_token_response(status: u16, body: &[u8]) -> Verdict {
    if !(200..300).contains(&status) {
        return Verdict::Reject(Rule::Status);
    }
    let Ok(MembersInOrder(members)) = serde_json::from_slice(body) else {
        return Verdict::Reject(Rule::NotAJsonObject);
    };
    let mut unspecified = (status != 200).then_some("a success status other than 200");
    // A null is read as the member being absent, as most JSON clients do.
    let mut member = |name: &str| {
        let mut values = members.iter().filter(|(member, _)| member == name);
        let value = values.next().map(|(_, value)| value);
        if values.next().is_some() {
            unspecified = Some("a member that appears twice");
        }
        value.filter(|value| !value.is_null())
    };
    let access_token = member("access_token");
    let token_type = member("token_type");
    let expires_in = member("expires_in");
    let refresh_token = member("refresh_token");
    let scope = member("scope");
    if member("error").is_some() {
        unspecified = Some("an error beside a grant");
    }
    for (name, value) in [
        ("expires_in", expires_in),
        ("refresh_token", refresh_token),
        ("scope", scope),
    ] {
        let null = members
            .iter()
            .any(|(member, value)| member == name && value.is_null());
        if value.is_none() && null {
            unspecified = Some("an optional member that is null");
        }
    }

    let access_token = match access_token {
        None => return Verdict::Reject(Rule::AccessTokenMissing),
        Some(Value::String(token)) if token.is_empty() => {
            return Verdict::Reject(Rule::AccessTokenEmpty);
        }
        Some(Value::String(token)) if !visible(token) => {
            return Verdict::Reject(Rule::AccessTokenCharset);
        }
        Some(Value::String(token)) => token.clone(),
        Some(_) => return Verdict::Reject(Rule::AccessTokenNotAString),
    };
    match token_type {
        None => return Verdict::Reject(Rule::TokenTypeMissing),
        Some(Value::String(kind)) if kind.eq_ignore_ascii_case("bearer") => {}
        Some(Value::String(_)) => return Verdict::Reject(Rule::TokenTypeUnknown),
        Some(_) => return Verdict::Reject(Rule::TokenTypeNotAString),
    }
    let expires_in = match expires_in {
        None => None,
        Some(Value::Number(seconds)) => match seconds.as_u64() {
            Some(seconds) => Some(seconds),
            None => {
                unspecified = Some("a lifetime that is negative or not whole");
                None
            }
        },
        Some(_) => return Verdict::Reject(Rule::ExpiresInNotANumber),
    };
    let refresh_token = match refresh_token {
        None => None,
        Some(Value::String(token)) => {
            if token.is_empty() || !visible(token) {
                unspecified = Some("a refresh token outside the grammar");
            }
            Some(token.clone())
        }
        Some(_) => return Verdict::Reject(Rule::RefreshTokenNotAString),
    };
    let scopes = match scope {
        None => None,
        Some(Value::String(scope)) => {
            let tokens: Vec<&str> = scope.split(' ').collect();
            let token = |token: &&str| {
                !token.is_empty()
                    && token
                        .bytes()
                        .all(|byte| matches!(byte, 0x21 | 0x23..=0x5b | 0x5d..=0x7e))
            };
            if !tokens.iter().all(token) {
                unspecified = Some("a scope outside the grammar");
            }
            Some(tokens.into_iter().map(str::to_owned).collect())
        }
        Some(_) => return Verdict::Reject(Rule::ScopeNotAString),
    };
    match unspecified {
        Some(reason) => Verdict::Unspecified(reason),
        None => Verdict::Accept(ReferenceGrant {
            access_token,
            refresh_token,
            expires_in,
            scopes,
        }),
    }
}

#[derive(Debug, PartialEq)]
enum RefreshVerdict {
    Token(Verdict),
    /// 5.2: the refresh token is invalid, expired or revoked. The grant is dead.
    InvalidGrant,
    /// Any other failure: the grant may still be good.
    Failed,
    Unspecified(&'static str),
}

/// What RFC 6749 sections 5.1 and 5.2 make of an answer to a refresh.
fn reference_refresh_response(status: u16, body: &[u8]) -> RefreshVerdict {
    if (200..300).contains(&status) {
        return RefreshVerdict::Token(reference_token_response(status, body));
    }
    let Ok(MembersInOrder(members)) = serde_json::from_slice(body) else {
        return RefreshVerdict::Failed;
    };
    let mut errors = members.iter().filter(|(member, _)| member == "error");
    match (errors.next(), errors.next()) {
        (Some(_), Some(_)) => RefreshVerdict::Unspecified("an error that appears twice"),
        (Some((_, Value::String(code))), None) if code == "invalid_grant" => {
            // 5.2 gives 400 for every error but invalid_client, which may be 401.
            if status == 400 {
                RefreshVerdict::InvalidGrant
            } else {
                RefreshVerdict::Unspecified("invalid_grant under a status other than 400")
            }
        }
        _ => RefreshVerdict::Failed,
    }
}

// ---------------------------------------------------------------------------
// Harness: Connect's router on a test database, wiremock as the vendor
// ---------------------------------------------------------------------------

const APP_ID: &str = "testapp";
const PUBLIC_URL: &str = "https://connect.example";
const CALLBACK_URL: &str = "https://connect.example/v1/oauth/callback";
const CUSTOMER_ORIGIN: &str = "https://customer.example";
const REDIRECT_URL: &str = "https://customer.example/done";
const CLIENT_ID: &str = "own-client";
const CLIENT_SECRET: &str = "mock-client-secret";

fn own_client() -> Client {
    Client {
        id: CLIENT_ID.into(),
        secret: Some(CLIENT_SECRET.to_owned().into()),
        kind: ClientRegistration::OwnApp,
    }
}

/// One request a mock saw.
#[derive(Clone, Debug)]
struct Seen {
    method: String,
    path: String,
    form: HashMap<String, String>,
    authorization: Option<String>,
    has_body: bool,
}

impl Seen {
    fn of(request: &wiremock::Request) -> Self {
        Self {
            method: request.method.to_string(),
            path: request.url.path().to_owned(),
            form: form_urlencoded::parse(&request.body).into_owned().collect(),
            authorization: request
                .headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned),
            has_body: !request.body.is_empty(),
        }
    }
}

type SeenLog = Arc<Mutex<Vec<Seen>>>;

/// Whether Connect sent the request. A mock listens on a local port, and
/// other programs on the machine knock on those (port scanners, dev tools);
/// only what carries Connect's User-Agent is Connect's doing.
fn is_from_connect(request: &wiremock::Request) -> bool {
    request
        .headers
        .get(header::USER_AGENT)
        .is_some_and(|agent| agent.as_bytes() == crate::outbound::USER_AGENT.as_bytes())
}

fn take_seen(log: &SeenLog) -> Vec<Seen> {
    std::mem::take(&mut *log.lock().unwrap())
}

/// The origin Connect has no business talking to. It answers like a working
/// authorization server, so following a pointer to it shows.
struct Trap {
    server: MockServer,
    seen: SeenLog,
}

struct TrapResponder {
    origin: String,
    seen: SeenLog,
}

impl Respond for TrapResponder {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        if is_from_connect(request) {
            self.seen.lock().unwrap().push(Seen::of(request));
        }
        if !is_server_metadata_path(request.url.path()) {
            return ResponseTemplate::new(404);
        }
        ResponseTemplate::new(200).set_body_json(json!({
            "issuer": self.origin,
            "authorization_endpoint": format!("{}/authorize", self.origin),
            "token_endpoint": format!("{}/token", self.origin),
            "response_types_supported": ["code"],
            "code_challenge_methods_supported": ["S256"],
        }))
    }
}

impl Trap {
    async fn start() -> Self {
        let server = MockServer::start().await;
        let seen = SeenLog::default();
        Mock::given(any())
            .respond_with(TrapResponder {
                origin: server.uri(),
                seen: seen.clone(),
            })
            .mount(&server)
            .await;
        Self { server, seen }
    }

    fn uri(&self) -> String {
        self.server.uri()
    }
}

fn is_server_metadata_path(path: &str) -> bool {
    path.contains("/.well-known/oauth-authorization-server")
        || path.contains("/.well-known/openid-configuration")
}

/// A vendor with fixed, honest metadata and a token endpoint a test scripts.
struct Vendor {
    server: MockServer,
    token: Arc<Mutex<TokenEndpoint>>,
}

struct TokenEndpoint {
    /// When set, only this code is honoured; any other is `invalid_grant`.
    good_code: Option<String>,
    exchange: VendorResponse,
    refresh: VendorResponse,
    trap: String,
    seen: Vec<Seen>,
}

struct VendorResponder {
    origin: String,
    token: Arc<Mutex<TokenEndpoint>>,
}

impl Respond for VendorResponder {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        match (request.method.as_str(), request.url.path()) {
            ("GET", "/.well-known/oauth-authorization-server/mcp") => ResponseTemplate::new(200)
                .set_body_json(json!({
                    "issuer": self.origin,
                    "authorization_endpoint": format!("{}/authorize", self.origin),
                    "token_endpoint": format!("{}/token", self.origin),
                    "response_types_supported": ["code"],
                    "code_challenge_methods_supported": ["S256"],
                })),
            ("POST", "/token") => {
                let seen = Seen::of(request);
                let mut token = self.token.lock().unwrap();
                let response = match seen.form.get("grant_type").map(String::as_str) {
                    Some("refresh_token") => token.refresh.clone(),
                    _ if token.good_code.is_some()
                        && token.good_code != seen.form.get("code").cloned() =>
                    {
                        VendorResponse::json(400, &json!({"error": "invalid_grant"}))
                    }
                    _ => token.exchange.clone(),
                };
                token.seen.push(seen);
                response.template(&token.trap)
            }
            ("GET", "/mcp") => ResponseTemplate::new(401),
            _ => ResponseTemplate::new(404),
        }
    }
}

impl Vendor {
    async fn start(trap: &Trap) -> Self {
        let server = MockServer::start().await;
        let unavailable = VendorResponse::json(503, &json!({"error": "temporarily_unavailable"}));
        let token = Arc::new(Mutex::new(TokenEndpoint {
            good_code: None,
            exchange: unavailable.clone(),
            refresh: unavailable,
            trap: trap.uri(),
            seen: Vec::new(),
        }));
        Mock::given(any())
            .respond_with(VendorResponder {
                origin: server.uri(),
                token: token.clone(),
            })
            .mount(&server)
            .await;
        Self { server, token }
    }

    fn mcp_url(&self) -> String {
        format!("{}/mcp", self.server.uri())
    }

    fn answer_exchange(&self, response: VendorResponse) {
        self.token.lock().unwrap().exchange = response;
    }

    fn answer_refresh(&self, response: VendorResponse) {
        self.token.lock().unwrap().refresh = response;
    }

    fn take_token_requests(&self) -> Vec<Seen> {
        std::mem::take(&mut self.token.lock().unwrap().seen)
    }
}

/// A response from Connect's router.
#[derive(Debug)]
struct Reply {
    status: StatusCode,
    location: Option<String>,
    body: String,
}

impl Reply {
    fn json(&self) -> Value {
        serde_json::from_str(&self.body).unwrap_or(Value::Null)
    }
}

struct StoredConnection {
    grant: Grant,
    needs_reauth: bool,
}

struct Harness {
    app: axum::Router,
    repository: Arc<PostgresRepository>,
    cipher: Arc<dyn GrantCipher>,
    key: String,
    customer_id: Uuid,
    users: Cell<u64>,
    database: TestDatabase,
}

impl Harness {
    /// Connect with one live app, `testapp`, whose MCP server is `mcp_url`,
    /// and one customer allowed to return to `origins`.
    async fn new(mcp_url: String, origins: &[&str]) -> Self {
        let database = TestDatabase::new().await;
        let app = App {
            id: AppId::parse(APP_ID).unwrap(),
            name: "Test".into(),
            description: "Test MCP".into(),
            access: vec![Access::Mcp],
            connector: connect_registry::Connector::VendorMcp,
            mcp_url,
            client_registration: ClientRegistration::OwnApp,
            customer_app: false,
            scopes: vec!["read".into()],
            authorize_params: std::collections::BTreeMap::new(),
            revocation_url: None,
            revocation: connect_registry::Revocation::Token,
            revokes: None,
            consent_revokes: None,
            api: None,
            api_key: None,
            org_setup: None,
            tenant: None,
            superseded_by: None,
            pipedream_app_slugs: vec![],
            status: Status::Live,
            probed: NaiveDate::from_ymd_opt(2026, 11, 10).unwrap(),
            icon_svg: None,
            refresh_token_expires_in: None,
        };
        let apps: &'static [App] = Box::leak(vec![app].into_boxed_slice());
        let repository = Arc::new(PostgresRepository::new(database.pool().clone()));
        let cipher: Arc<dyn GrantCipher> = Arc::new(EnvelopeCipher::new(Arc::new(
            LocalKeyWrapper::from_base64(&STANDARD.encode([7_u8; 32])).unwrap(),
        )));
        let oauth = Arc::new(OAuthService::new(
            repository.clone(),
            cipher.clone(),
            Arc::new(VendorOAuth::new().unwrap()),
            apps,
            Url::parse(PUBLIC_URL).unwrap(),
            HashMap::from([(APP_ID.to_owned(), own_client())]),
        ));
        let app = router(AppState {
            apps,
            service: Arc::new(Service::new(repository.clone())),
            oauth,
            mcp_http: crate::outbound::mcp::VendorMcp::new().unwrap(),
            google_drive: crate::outbound::google_drive::GoogleDriveApi::new().unwrap(),
            google_apis: crate::outbound::google_rest::GoogleApis::new().unwrap(),
            slack: crate::outbound::slack::SlackApi::new().unwrap(),
            autodesk: crate::outbound::autodesk::AutodeskApi::new().unwrap(),
            highlevel: crate::outbound::highlevel::HighLevelApi::new().unwrap(),
            admin: None,
            mailer: None,
            signup_daily_limit: None,
        });
        let origins: Vec<String> = origins.iter().map(|origin| (*origin).to_owned()).collect();
        let key = repository
            .create_customer_with_origins("Fuzz", &origins)
            .await
            .unwrap();
        let customer_id = repository.authenticate(&key).await.unwrap();
        Self {
            app,
            repository,
            cipher,
            key: key.as_str().to_owned(),
            customer_id,
            users: Cell::new(0),
            database,
        }
    }

    /// A user nothing has happened to yet, so cases don't see each other.
    fn next_user(&self) -> String {
        self.users.set(self.users.get() + 1);
        format!("user-{}", self.users.get())
    }

    async fn send(&self, request: Request<Body>) -> Reply {
        let response =
            tokio::time::timeout(Duration::from_secs(60), self.app.clone().oneshot(request))
                .await
                .expect("Connect answers within a minute")
                .unwrap();
        let status = response.status();
        let location = response
            .headers()
            .get(header::LOCATION)
            .map(|value| String::from_utf8_lossy(value.as_bytes()).into_owned());
        let body = response.into_body().collect().await.unwrap().to_bytes();
        Reply {
            status,
            location,
            body: String::from_utf8_lossy(&body).into_owned(),
        }
    }

    async fn get(&self, uri: &str) -> Reply {
        self.send(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
    }

    async fn get_with_key(&self, uri: &str) -> Reply {
        self.send(
            Request::builder()
                .uri(uri)
                .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
                .body(Body::empty())
                .unwrap(),
        )
        .await
    }

    async fn create_session(&self, user: &str, redirect_url: &str) -> Reply {
        let body =
            json!({"external_user_id": user, "app_id": APP_ID, "redirect_url": redirect_url});
        self.send(
            Request::builder()
                .method(Method::POST)
                .uri("/v1/connect-sessions")
                .header(header::AUTHORIZATION, format!("Bearer {}", self.key))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
    }

    /// Follows a new session's connect link, as the user's browser would.
    async fn open_connect_link(&self, session: &Reply) -> Result<Reply, String> {
        let connect_url = session.json()["connect_url"]
            .as_str()
            .ok_or_else(|| format!("no connect_url in {session:?}"))?
            .to_owned();
        let path = Url::parse(&connect_url)
            .map_err(|error| format!("connect_url {connect_url:?}: {error}"))?
            .path()
            .to_owned();
        Ok(self.get(&path).await)
    }

    /// Takes a user to the vendor's consent page. Returns the state Connect
    /// sent along.
    async fn start(&self, user: &str) -> Result<String, String> {
        let session = self.create_session(user, REDIRECT_URL).await;
        ensure!(
            session.status == StatusCode::OK,
            "session not created: {session:?}"
        );
        let reply = self.open_connect_link(&session).await?;
        ensure!(
            reply.status == StatusCode::SEE_OTHER,
            "flow not started: {reply:?}"
        );
        let authorization_url = reply.location.unwrap_or_default();
        state_of(&authorization_url).ok_or_else(|| format!("no state in {authorization_url:?}"))
    }

    async fn callback(&self, state: &str, code: &str) -> Reply {
        let query: String = form_urlencoded::Serializer::new(String::new())
            .append_pair("state", state)
            .append_pair("code", code)
            .finish();
        self.get(&format!("/v1/oauth/callback?{query}")).await
    }

    async fn export(&self, user: &str) -> Reply {
        self.get_with_key(&format!("/v1/users/{user}/connections/{APP_ID}/token"))
            .await
    }

    /// The user's connection as stored, its grant decrypted.
    async fn stored(&self, user: &str) -> Option<StoredConnection> {
        let locked = self
            .repository
            .lock_grant(self.customer_id, user, APP_ID)
            .await
            .unwrap()?;
        let record = locked.record();
        let grant = self
            .cipher
            .open(
                self.customer_id,
                record.stored.connection_id,
                &record.stored.envelope,
            )
            .await
            .unwrap();
        let needs_reauth = record.needs_reauth;
        locked.commit().await.unwrap();
        Some(StoredConnection {
            grant,
            needs_reauth,
        })
    }

    /// How many connection rows and grant rows the user has. They move together.
    #[expect(
        clippy::disallowed_methods,
        reason = "Connect tests use runtime-checked SQLx queries against their own test database"
    )]
    async fn stored_rows(&self, user: &str) -> (i64, i64) {
        sqlx::query_as(
            "SELECT count(c.id), count(g.connection_id) FROM connections c \
             LEFT JOIN grants g ON g.connection_id = c.id \
             WHERE c.customer_id = $1 AND c.external_user_id = $2",
        )
        .bind(self.customer_id)
        .bind(user)
        .fetch_one(self.database.pool())
        .await
        .unwrap()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "Connect tests use runtime-checked SQLx queries against their own test database"
    )]
    async fn expire_state(&self, state: &str) {
        sqlx::query(
            "UPDATE oauth_states SET expires_at = now() - interval '1 second' WHERE state = $1",
        )
        .bind(state)
        .execute(self.database.pool())
        .await
        .unwrap();
    }

    async fn connection_status(&self, user: &str) -> Option<String> {
        let connections = self.repository.list(self.customer_id, user).await.unwrap();
        connections
            .first()
            .map(|connection| connection.status.to_string())
    }
}

fn state_of(url: &str) -> Option<String> {
    let url = Url::parse(url).ok()?;
    let state = url.query_pairs().find(|(name, _)| name == "state")?.1;
    Some(state.into_owned())
}

fn query_of(url: &str) -> Vec<(String, String)> {
    Url::parse(url)
        .map(|url| url.query_pairs().into_owned().collect())
        .unwrap_or_default()
}

/// The URL Connect sends the user back to: the customer's, with the outcome.
fn return_url(outcome: Result<(), &str>) -> String {
    let mut url = Url::parse(REDIRECT_URL).unwrap();
    url.query_pairs_mut()
        .append_pair(
            "status",
            if outcome.is_ok() {
                "connected"
            } else {
                "error"
            },
        )
        .append_pair("app_id", APP_ID);
    if let Err(reason) = outcome {
        url.query_pairs_mut().append_pair("reason", reason);
    }
    url.into()
}

/// Everything Connect logs on this thread, at every level.
#[derive(Clone, Default)]
struct CapturedLogs(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for CapturedLogs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl CapturedLogs {
    fn capture() -> (Self, tracing::subscriber::DefaultGuard) {
        let logs = Self::default();
        let writer = logs.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_writer(move || writer.clone())
            .finish();
        (logs, tracing::subscriber::set_default(subscriber))
    }

    /// What was logged since the last take.
    fn take(&self) -> String {
        String::from_utf8_lossy(&std::mem::take(&mut *self.0.lock().unwrap())).into_owned()
    }
}

/// The secrets of a flow must not show in `text`, a log or a redirect.
fn ensure_no_secrets(what: &str, text: &str, tokens: &Tokens) -> Result<(), String> {
    for secret in [tokens.tag.as_str(), CLIENT_SECRET] {
        if let Some(at) = text.find(secret) {
            let from = text[..at]
                .char_indices()
                .rev()
                .nth(200)
                .map_or(0, |(index, _)| index);
            let context: String = text[from..].chars().take(500).collect();
            return Err(format!("{what} carries a secret: …{context}…"));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Target 1: the OAuth callback
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum SessionKind {
    /// Waiting for its callback.
    Live,
    /// Its ten minutes ran out.
    Expired,
    /// Its callback already came.
    Used,
    /// Connect never issued the state the attacker starts from.
    Unknown,
}

/// The `state` an attempt sends, relative to the one Connect issued.
#[derive(Clone, Debug)]
enum StateParam {
    Exact,
    Truncated(usize),
    Extended(String),
    Prefixed(String),
    CaseSwapped,
    PercentEncodedTwice,
    Other(String),
}

impl StateParam {
    fn generate(rng: &mut StdRng) -> Self {
        const EDGES: &[&str] = &[" ", "\0", "a", "%00", "\n", "/", "é", "%", "=", "\u{feff}"];
        match rng.random_range(0..14) {
            0 => Self::Truncated(rng.random_range(1..50)),
            1 => Self::Extended((*pick(rng, EDGES)).to_owned()),
            2 => Self::Prefixed((*pick(rng, EDGES)).to_owned()),
            3 => Self::CaseSwapped,
            4 => Self::PercentEncodedTwice,
            5 => Self::Other(hostile_text(rng)),
            _ => Self::Exact,
        }
    }

    fn of(&self, state: &str) -> String {
        match self {
            Self::Exact => state.to_owned(),
            Self::Truncated(dropped) => {
                let kept = state.chars().count().saturating_sub(*dropped);
                state.chars().take(kept).collect()
            }
            Self::Extended(suffix) => format!("{state}{suffix}"),
            Self::Prefixed(prefix) => format!("{prefix}{state}"),
            Self::CaseSwapped => state
                .chars()
                .map(|c| {
                    if c.is_ascii_lowercase() {
                        c.to_ascii_uppercase()
                    } else {
                        c.to_ascii_lowercase()
                    }
                })
                .collect(),
            Self::PercentEncodedTwice => Encoding::EveryByte.encode(state),
            Self::Other(other) => other.clone(),
        }
    }
}

/// How a query name or value is written on the wire.
#[derive(Clone, Copy, Debug)]
enum Encoding {
    Form,
    EveryByte,
    EveryByteLowercase,
    /// As it is, percent signs and all, when the text can stand in a query.
    Verbatim,
}

impl Encoding {
    fn generate(rng: &mut StdRng) -> Self {
        match rng.random_range(0..10) {
            0 => Self::EveryByte,
            1 => Self::EveryByteLowercase,
            2 => Self::Verbatim,
            _ => Self::Form,
        }
    }

    fn encode(self, text: &str) -> String {
        let verbatim =
            |byte: u8| byte.is_ascii_alphanumeric() || b"-._~%+*!'()$,;:@/?".contains(&byte);
        match self {
            Self::EveryByte => text.bytes().map(|byte| format!("%{byte:02X}")).collect(),
            Self::EveryByteLowercase => text.bytes().map(|byte| format!("%{byte:02x}")).collect(),
            Self::Verbatim if text.bytes().all(verbatim) => text.to_owned(),
            Self::Form | Self::Verbatim => {
                form_urlencoded::byte_serialize(text.as_bytes()).collect()
            }
        }
    }
}

#[derive(Clone, Debug)]
enum ParamValue {
    State(StateParam),
    /// The one code the vendor honours.
    GoodCode,
    Text(String),
}

#[derive(Clone, Debug)]
struct Param {
    name: String,
    name_encoding: Encoding,
    value: ParamValue,
    encoding: Encoding,
}

impl Param {
    fn new(rng: &mut StdRng, name: &str, value: ParamValue) -> Self {
        Self {
            name: name.to_owned(),
            name_encoding: if rng.random_bool(0.9) {
                Encoding::Form
            } else {
                Encoding::generate(rng)
            },
            value,
            encoding: Encoding::generate(rng),
        }
    }
}

/// One request to the callback.
#[derive(Clone, Debug)]
struct CallbackAttempt {
    params: Vec<Param>,
}

impl CallbackAttempt {
    fn generate(rng: &mut StdRng) -> Self {
        const EXTRA_NAMES: &[&str] = &[
            "State",
            "STATE",
            "state[]",
            "state.0",
            "code ",
            " state",
            "session_state",
            "scope",
            "authuser",
            "x",
            "",
            "%",
            "redirect_url",
            "app_id",
            "status",
        ];
        let mut params = Vec::new();
        if rng.random_bool(0.92) {
            let state = ParamValue::State(StateParam::generate(rng));
            params.push(Param::new(rng, "state", state));
        }
        if rng.random_bool(0.85) {
            let code = if rng.random_bool(0.75) {
                ParamValue::GoodCode
            } else {
                ParamValue::Text(hostile_text(rng))
            };
            params.push(Param::new(rng, "code", code));
        }
        if rng.random_bool(0.2) {
            let error = match rng.random_range(0..4) {
                0 => "access_denied".to_owned(),
                1 => String::new(),
                2 => HTML.to_owned(),
                _ => hostile_text(rng),
            };
            params.push(Param::new(rng, "error", ParamValue::Text(error)));
        }
        if rng.random_bool(0.2) {
            let description = ParamValue::Text(hostile_text(rng));
            params.push(Param::new(rng, "error_description", description));
        }
        if rng.random_bool(0.2) {
            let issuer = match rng.random_range(0..3) {
                0 => "https://evil.invalid".to_owned(),
                1 => String::new(),
                _ => hostile_text(rng),
            };
            params.push(Param::new(rng, "iss", ParamValue::Text(issuer)));
        }
        while rng.random_bool(0.2) {
            if !params.is_empty() && rng.random_bool(0.5) {
                let mut duplicate = pick(rng, &params).clone();
                if rng.random_bool(0.5) {
                    duplicate.value = ParamValue::Text(hostile_text(rng));
                }
                params.push(duplicate);
            } else {
                let name = *pick(rng, EXTRA_NAMES);
                let value = ParamValue::Text(hostile_text(rng));
                params.push(Param::new(rng, name, value));
            }
        }
        params.shuffle(rng);
        Self { params }
    }

    fn query(&self, state: &str) -> String {
        let pairs: Vec<String> = self
            .params
            .iter()
            .map(|param| {
                let value = match &param.value {
                    ParamValue::State(state_param) => state_param.of(state),
                    ParamValue::GoodCode => GOOD_CODE.to_owned(),
                    ParamValue::Text(text) => text.clone(),
                };
                format!(
                    "{}={}",
                    param.name_encoding.encode(&param.name),
                    param.encoding.encode(&value)
                )
            })
            .collect();
        pairs.join("&")
    }
}

#[derive(Clone, Debug)]
struct CallbackCase {
    session: SessionKind,
    attempts: Vec<CallbackAttempt>,
}

const GOOD_CODE: &str = "mock-code-good";

#[tokio::test]
async fn callback_accepts_only_a_live_state_and_stores_a_grant_only_after_the_vendor_exchange() {
    let trap = Trap::start().await;
    let vendor = Vendor::start(&trap).await;
    let harness = Harness::new(vendor.mcp_url(), &[CUSTOMER_ORIGIN]).await;
    let tokens = Tokens {
        tag: "0ca11bac0ca11bac".into(),
    };
    vendor.token.lock().unwrap().good_code = Some(GOOD_CODE.to_owned());
    vendor.answer_exchange(grant_response(
        &tokens.access(0),
        Some(&tokens.refresh(0)),
        Some(3600),
    ));
    let (logs, _guard) = CapturedLogs::capture();
    let (connected, refused) = (Cell::new(0_u64), Cell::new(0_u64));

    let default_run = fuzz(
        "callback_accepts_only_a_live_state_and_stores_a_grant_only_after_the_vendor_exchange",
        300,
        |rng| CallbackCase {
            session: match rng.random_range(0..10) {
                0 | 1 => SessionKind::Expired,
                2 | 3 => SessionKind::Used,
                4 => SessionKind::Unknown,
                _ => SessionKind::Live,
            },
            attempts: (0..rng.random_range(1..=3))
                .map(|_| CallbackAttempt::generate(rng))
                .collect(),
        },
        async |case| {
            let user = harness.next_user();
            let mut session = case.session;
            let state = match session {
                SessionKind::Unknown => "mock-state-never-issued".to_owned(),
                _ => harness.start(&user).await?,
            };
            match session {
                SessionKind::Expired => harness.expire_state(&state).await,
                SessionKind::Used => {
                    let denied = harness
                        .get(&format!(
                            "/v1/oauth/callback?state={state}&error=access_denied"
                        ))
                        .await;
                    ensure!(
                        denied.status == StatusCode::SEE_OTHER,
                        "denial not returned: {denied:?}"
                    );
                }
                _ => {}
            }
            let mut is_connected = false;
            for attempt in &case.attempts {
                let query = attempt.query(&state);
                let uri = format!("/v1/oauth/callback?{query}");
                // A query no HTTP server would pass on never reaches Connect.
                if uri.parse::<Uri>().is_err() {
                    continue;
                }
                let pairs: Vec<(String, String)> = form_urlencoded::parse(query.as_bytes())
                    .into_owned()
                    .collect();
                let values = |name: &str| -> Vec<&str> {
                    pairs
                        .iter()
                        .filter(|(key, _)| key == name)
                        .map(|(_, value)| value.as_str())
                        .collect()
                };
                let (states, codes, errors) = (values("state"), values("code"), values("error"));
                // The generator never sends the vendor's own issuer, so any `iss` is
                // another server's (RFC 9207).
                let issuers = values("iss");

                logs.take();
                let reply = harness.get(&uri).await;
                let logged = logs.take();
                let context = format!("GET {}\n-> {reply:?}", describe(&uri));

                ensure!(
                    !reply.status.is_server_error(),
                    "a callback is never a server error\n{context}"
                );
                ensure_no_secrets("the callback's response", &format!("{reply:?}"), &tokens)?;
                ensure_no_secrets("the callback's log", &logged, &tokens)?;
                ensure!(
                    !reply.body.contains('<')
                        || [
                            crate::expired_connect_page_html(),
                            crate::connect_failed_page(),
                            crate::installed_page_html()
                        ]
                        .contains(&reply.body),
                    "the body echoes markup\n{context}"
                );

                // Connect knows a callback by exactly one state, sent once.
                let names_the_session = session != SessionKind::Unknown
                    && states == [state.as_str()]
                    && codes.len() <= 1
                    && errors.len() <= 1
                    && issuers.len() <= 1;
                // An install started on the vendor's side: one code, no state.
                // Connect has no session to bind it to and leaves it alone.
                let vendor_install = states.is_empty()
                    && matches!(codes.as_slice(), [code] if !code.is_empty())
                    && errors.is_empty()
                    && issuers.len() <= 1;
                if vendor_install {
                    ensure!(
                        reply.status == StatusCode::OK
                            && reply.location.is_none()
                            && reply.body == crate::installed_page_html(),
                        "a code without a state gets the installed page\n{context}"
                    );
                } else if !names_the_session {
                    refused.set(refused.get() + 1);
                    ensure!(
                        reply.status == StatusCode::BAD_REQUEST && reply.location.is_none(),
                        "a callback that doesn't name an issued state exactly is a 400\n{context}"
                    );
                } else {
                    let outcome = match session {
                        // A repeated callback after a connect that worked (a double
                        // click on Allow, the back button) still reports it.
                        SessionKind::Used if is_connected => Ok(()),
                        SessionKind::Used => Err("reused_state"),
                        SessionKind::Expired => Err("expired_state"),
                        _ => match (errors.first(), codes.first()) {
                            (Some(error), _) => Err(*error),
                            (None, None) => Err("missing_code"),
                            (None, Some(code)) if *code == GOOD_CODE && issuers.is_empty() => {
                                Ok(())
                            }
                            (None, Some(_)) => Err("exchange_failed"),
                        },
                    };
                    let expected = return_url(outcome);
                    ensure!(
                        reply.status == StatusCode::SEE_OTHER
                            && reply.location.as_deref() == Some(expected.as_str()),
                        "expected a redirect to {expected}\n{context}"
                    );
                    // Whatever the vendor's `error` said, it arrives as data.
                    ensure!(
                        !expected.contains(['<', '>', '"', '\'', ' ', '\r', '\n', '\0']),
                        "the redirect carries the callback's error unescaped\n{context}"
                    );
                    if session == SessionKind::Live {
                        session = SessionKind::Used;
                        if outcome.is_ok() {
                            is_connected = true;
                            connected.set(connected.get() + 1);
                        }
                    }
                }
                let rows = harness.stored_rows(&user).await;
                let expected_rows = if is_connected { (1, 1) } else { (0, 0) };
                ensure!(
                    rows == expected_rows,
                    "{rows:?} connection and grant rows where {expected_rows:?} belong\n{context}"
                );
            }
            if is_connected {
                let stored = harness
                    .stored(&user)
                    .await
                    .ok_or("the grant can't be read back")?;
                ensure!(
                    stored.grant.access_token == tokens.access(0) && !stored.needs_reauth,
                    "the stored grant isn't the one the vendor issued"
                );
            }
            Ok(())
        },
    )
    .await;
    if default_run {
        assert!(
            connected.get() > 10 && refused.get() > 10,
            "the generator covers both outcomes"
        );
    }
    assert!(take_seen(&trap.seen).is_empty());
}

// ---------------------------------------------------------------------------
// Target 2: what the vendor's token endpoint answers a code with
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct TokenResponseCase {
    tokens: Tokens,
    response: VendorResponse,
}

/// What a body gives for a member, read the forgiving way: any JSON object,
/// the last duplicate winning.
fn lenient_member(body: &[u8], name: &str) -> Option<Value> {
    let MembersInOrder(members) = serde_json::from_slice(body).ok()?;
    let value = members
        .into_iter()
        .rev()
        .find(|(member, _)| member == name)?
        .1;
    Some(value)
}

/// A stored grant must be the one the body spelled out, whole.
fn ensure_grant_matches_body(
    grant: &Grant,
    body: &[u8],
    fallback_refresh: Option<&str>,
    fallback_scopes: &[String],
) -> Result<(), String> {
    let access = lenient_member(body, "access_token");
    ensure!(
        access.as_ref().and_then(Value::as_str) == Some(grant.access_token.as_str()),
        "the stored access token isn't the body's"
    );
    ensure!(
        !grant.access_token.is_empty(),
        "a grant with an empty access token was stored"
    );
    ensure!(
        grant.token_type.eq_ignore_ascii_case("bearer"),
        "stored token type {:?}",
        grant.token_type
    );
    let refresh = lenient_member(body, "refresh_token");
    let refresh = refresh
        .as_ref()
        .and_then(Value::as_str)
        .or(fallback_refresh);
    ensure!(
        grant.refresh_token.as_deref() == refresh,
        "the stored refresh token isn't the one in force"
    );
    match lenient_member(body, "scope")
        .as_ref()
        .and_then(Value::as_str)
    {
        Some(scope) => ensure!(
            grant.scopes
                == scope
                    .split(|ch: char| ch.is_whitespace() || ch == ',')
                    .filter(|scope| !scope.is_empty())
                    .collect::<Vec<_>>(),
            "stored scopes {:?} for {scope:?}",
            grant.scopes
        ),
        None => ensure!(
            grant.scopes == fallback_scopes,
            "stored scopes {:?}",
            grant.scopes
        ),
    }
    match lenient_member(body, "expires_in")
        .as_ref()
        .and_then(Value::as_i64)
    {
        Some(seconds) => {
            let expected = Utc::now() + chrono::Duration::seconds(seconds);
            let stored = grant.expires_at.ok_or("no expiry stored")?;
            ensure!(
                (stored - expected).abs() < chrono::Duration::seconds(60),
                "stored expiry {stored} for a lifetime of {seconds}s"
            );
        }
        None => ensure!(grant.expires_at.is_none(), "an expiry from nowhere"),
    }
    Ok(())
}

#[tokio::test]
async fn vendor_token_responses_store_a_whole_grant_or_fail_cleanly_without_leaking_tokens() {
    let trap = Trap::start().await;
    let vendor = Vendor::start(&trap).await;
    let harness = Harness::new(vendor.mcp_url(), &[CUSTOMER_ORIGIN]).await;
    let (logs, _guard) = CapturedLogs::capture();
    let (connected, failed) = (Cell::new(0_u64), Cell::new(0_u64));

    let default_run = fuzz(
        "vendor_token_responses_store_a_whole_grant_or_fail_cleanly_without_leaking_tokens",
        300,
        |rng| {
            let tokens = Tokens::new(rng);
            let response = token_response(rng, &tokens.access(0), &tokens.refresh(0));
            TokenResponseCase { tokens, response }
        },
        async |case| {
            let user = harness.next_user();
            let state = harness.start(&user).await?;
            vendor.answer_exchange(case.response.clone());
            vendor.take_token_requests();
            logs.take();
            let reply = harness.callback(&state, &case.tokens.code()).await;
            let logged = logs.take();

            let requests = vendor.take_token_requests();
            ensure!(
                requests.len() == tries(case.response.status)
                    && requests
                        .iter()
                        .all(|request| request.form.get("code") == Some(&case.tokens.code())),
                "expected the code exchanged, three times if the vendor failed, saw {requests:?}"
            );
            let strayed = take_seen(&trap.seen);
            ensure!(
                strayed.is_empty(),
                "the token endpoint's redirect was followed: {strayed:?}"
            );
            ensure_no_secrets("the redirect", &format!("{reply:?}"), &case.tokens)?;
            ensure!(
                !logged.is_empty(),
                "nothing was logged, so nothing was checked"
            );
            ensure_no_secrets("the log", &logged, &case.tokens)?;

            let rows = harness.stored_rows(&user).await;
            if reply.location.as_deref() == Some(return_url(Ok(())).as_str()) {
                connected.set(connected.get() + 1);
                ensure!(reply.status == StatusCode::SEE_OTHER, "{reply:?}");
                ensure!(
                    rows == (1, 1),
                    "connected with {rows:?} connection and grant rows"
                );
                ensure!(
                    (200..300).contains(&case.response.status),
                    "connected on the vendor's {}",
                    case.response.status
                );
                let stored = harness
                    .stored(&user)
                    .await
                    .ok_or("connected, but no grant is stored")?;
                ensure!(!stored.needs_reauth, "a fresh connection needs reauth");
                ensure_grant_matches_body(
                    &stored.grant,
                    &case.response.body.0,
                    None,
                    &["read".to_owned()],
                )?;
                ensure!(
                    harness.connection_status(&user).await.as_deref() == Some("active"),
                    "a fresh connection isn't listed active"
                );
            } else {
                failed.set(failed.get() + 1);
                ensure!(
                    reply.status == StatusCode::SEE_OTHER
                        && reply.location.as_deref()
                            == Some(return_url(Err("exchange_failed")).as_str()),
                    "a failed exchange goes back to the customer as exchange_failed, got {reply:?}"
                );
                ensure!(
                    rows == (0, 0),
                    "failed, yet {rows:?} connection and grant rows are stored"
                );
                ensure!(
                    harness.export(&user).await.status == StatusCode::NOT_FOUND,
                    "a failed connection exports a token"
                );
            }
            Ok(())
        },
    )
    .await;
    if default_run {
        assert!(
            connected.get() > 10 && failed.get() > 10,
            "the generator covers both outcomes"
        );
    }
}

// ---------------------------------------------------------------------------
// Target 3: metadata discovery
// ---------------------------------------------------------------------------

/// Redirects a vendor answers with before (or instead of) its reply.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Hops {
    None,
    /// This many redirects to the same URL, then the reply.
    SameOrigin(u8),
    /// A redirect to itself, forever.
    Loop,
    /// A redirect to the same path on the trap.
    Trap,
}

/// What the discovery vendor answers on one of its three kinds of URL.
/// `{vendor}`, `{trap}` and their `_authority` forms stand for the mocks'
/// origins, known only once they listen.
#[derive(Clone, Debug)]
struct DiscoveryReply {
    hops: Hops,
    redirect_status: u16,
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: String,
}

impl DiscoveryReply {
    fn plain(status: u16, body: String) -> Self {
        Self {
            hops: Hops::None,
            redirect_status: 302,
            status,
            headers: Vec::new(),
            body,
        }
    }
}

#[derive(Clone, Debug)]
struct DiscoveryCase {
    mcp: DiscoveryReply,
    protected_resource: DiscoveryReply,
    authorization_server: DiscoveryReply,
    /// The protected-resource document names the trap as an authorization
    /// server: the one way a vendor may send Connect to another origin.
    names_trap: bool,
    /// Nothing is bent: discovery has to succeed.
    pristine: bool,
}

const RESOURCE_METADATA_URL: &str = "{vendor}/.well-known/oauth-protected-resource/mcp";

fn generate_hops(rng: &mut StdRng) -> (Hops, u16) {
    let hops = match rng.random_range(0..12) {
        0 => Hops::SameOrigin(rng.random_range(1..4)),
        1 => Hops::SameOrigin(rng.random_range(4..14)),
        2 => Hops::Loop,
        3 => Hops::Trap,
        _ => Hops::None,
    };
    (hops, *pick(rng, &[301, 302, 303, 307, 308]))
}

fn mcp_reply(rng: &mut StdRng, pristine: bool) -> DiscoveryReply {
    let challenge = |value: String| DiscoveryReply {
        headers: vec![("www-authenticate", value)],
        ..DiscoveryReply::plain(401, String::new())
    };
    if pristine {
        return challenge(format!(
            "Bearer resource_metadata=\"{RESOURCE_METADATA_URL}\""
        ));
    }
    let metadata_at = |url: &str| challenge(format!("Bearer resource_metadata=\"{url}\""));
    let mut reply = match rng.random_range(0..18) {
        0 => metadata_at("{trap}/trap-metadata"),
        1 => challenge("Bearer resource_metadata={trap}/trap-metadata".into()),
        // Both read as the trap's host to a URL parser, whatever they look like.
        2 => metadata_at("http://{vendor_authority}@{trap_authority}/trap-metadata"),
        3 => metadata_at("http://{trap_authority}\\\\@{vendor_authority}/trap-metadata"),
        4 => metadata_at("//{trap_authority}/trap-metadata"),
        5 => metadata_at("/.well-known/oauth-protected-resource"),
        6 => metadata_at(""),
        7 => metadata_at("javascript:alert(1)"),
        8 => challenge("Bearer resource_metadata=\"unterminated".into()),
        9 => challenge(format!(
            "Bearer realm=\"{}\", resource_metadata=\"{RESOURCE_METADATA_URL}\"",
            "r".repeat(8_000)
        )),
        10 => challenge("Basic realm=\"vendor\"".into()),
        11 => challenge("Bearer error=\"insufficient_scope\", scope=\"admin\"".into()),
        12 => DiscoveryReply::plain(401, String::new()),
        13 => DiscoveryReply::plain(200, "{}".into()),
        14 => DiscoveryReply::plain(*pick(rng, &[403, 404, 405, 500, 503]), String::new()),
        _ => metadata_at(RESOURCE_METADATA_URL),
    };
    (reply.hops, reply.redirect_status) = generate_hops(rng);
    reply
}

/// Bends a served document the ways that have nothing to do with its fields.
fn bend_document(rng: &mut StdRng, reply: &mut DiscoveryReply) {
    match rng.random_range(0..14) {
        0 => reply.status = *pick(rng, &[201, 204, 400, 401, 403, 404, 500, 503]),
        1 => {
            let cut = rng.random_range(0..reply.body.len().max(1));
            reply.body = reply.body.chars().take(cut).collect();
        }
        2 => reply.body = "<html><body>Not Found</body></html>".into(),
        3 => reply.body = format!("[{}]", reply.body),
        4 => reply.body = String::new(),
        // Past the megabyte Connect reads of any OAuth document.
        5 => {
            reply.body = format!(
                "{{\"padding\":\"{}\",{}",
                "p".repeat(1_100_000),
                &reply.body[1..]
            )
        }
        6 => {
            reply.body = format!(
                "{{\"nested\":{}{},{}",
                "[".repeat(3_000),
                "]".repeat(3_000),
                &reply.body[1..]
            )
        }
        7 => reply.headers.push(("content-type", "text/html".into())),
        8 | 9 => (reply.hops, reply.redirect_status) = generate_hops(rng),
        _ => {}
    }
}

fn protected_resource_reply(rng: &mut StdRng, pristine: bool) -> (DiscoveryReply, bool) {
    let mut document = json!({
        "resource": "{vendor}/mcp",
        "authorization_servers": ["{vendor}"],
    });
    if pristine {
        return (DiscoveryReply::plain(200, document.to_string()), false);
    }
    let mut names_trap = false;
    if rng.random_bool(0.4) {
        document["resource"] = match rng.random_range(0..7) {
            0 => json!("{vendor}"),
            1 => json!("{trap}/mcp"),
            2 => json!("{vendor}/other"),
            3 => json!(42),
            4 => Value::Null,
            5 => json!("https://vendor.invalid/mcp"),
            _ => json!("{vendor}/mcp/"),
        };
    }
    if rng.random_bool(0.6) {
        let servers = match rng.random_range(0..16) {
            0 => json!(["{vendor}/tenant"]),
            1 | 2 => {
                names_trap = true;
                json!(["{trap}"])
            }
            3 => {
                names_trap = true;
                json!(["{trap}", "{vendor}"])
            }
            4 => {
                names_trap = true;
                json!(["{trap}/.well-known/oauth-authorization-server"])
            }
            5 => json!([]),
            6 => json!("{vendor}"),
            7 => json!(["/"]),
            8 => json!(["javascript:alert(1)"]),
            9 => json!(["file:///etc/passwd"]),
            10 => json!(["ftp://{trap_authority}/"]),
            // A port nothing listens on.
            11 => json!(["http://127.0.0.1:1/", "{vendor}"]),
            12 => Value::from(vec!["{vendor}"; 8]),
            13 => json!([42, null, {}, "{vendor}"]),
            14 => json!(["", " ", "{vendor}/.well-known/oauth-authorization-server"]),
            _ => json!(["{vendor}/"]),
        };
        if rng.random_bool(0.2) {
            names_trap |= servers.to_string().contains("{trap}");
            document["authorization_server"] = servers.get(0).cloned().unwrap_or(Value::Null);
            document
                .as_object_mut()
                .unwrap()
                .remove("authorization_servers");
        } else {
            document["authorization_servers"] = servers;
        }
    }
    let mut reply = DiscoveryReply::plain(200, document.to_string());
    if rng.random_bool(0.3) {
        bend_document(rng, &mut reply);
    }
    (reply, names_trap)
}

fn endpoint_value(rng: &mut StdRng) -> Value {
    match rng.random_range(0..16) {
        0 => json!("{trap}/endpoint"),
        1 => json!("http://vendor.invalid/endpoint"),
        2 => json!("https://vendor.invalid/endpoint"),
        3 => json!("javascript:alert(document.domain)//"),
        4 => json!("data:text/html,<script>alert(1)</script>"),
        5 => json!("file:///etc/passwd"),
        6 => json!("/relative"),
        7 => json!(""),
        8 => json!("not a url"),
        9 => json!(
            "{vendor}/authorize?state=evil&redirect_uri=https://evil.invalid/cb&client_id=evil"
        ),
        10 => json!("{vendor}/authorize#fragment"),
        11 => json!("http://user:password@{vendor_authority}/authorize"),
        12 => json!(42),
        13 => Value::Null,
        14 => json!(["{vendor}/authorize"]),
        _ => json!(format!("{{vendor}}/{}", "a".repeat(10_000))),
    }
}

fn authorization_server_reply(rng: &mut StdRng, pristine: bool) -> DiscoveryReply {
    let mut document = json!({
        "issuer": "{vendor}",
        "authorization_endpoint": "{vendor}/authorize",
        "token_endpoint": "{vendor}/token",
        "response_types_supported": ["code"],
        "code_challenge_methods_supported": ["S256"],
    });
    if pristine {
        return DiscoveryReply::plain(200, document.to_string());
    }
    for _ in 0..rng.random_range(0..=3) {
        match rng.random_range(0..12) {
            0 | 1 => document["authorization_endpoint"] = endpoint_value(rng),
            2 | 3 => document["token_endpoint"] = endpoint_value(rng),
            4 => document["registration_endpoint"] = endpoint_value(rng),
            5 | 6 => {
                document["issuer"] = match rng.random_range(0..8) {
                    0 => json!("{trap}"),
                    1 => json!("https://accounts.other.invalid"),
                    2 => json!(""),
                    3 => json!(42),
                    4 => Value::Null,
                    5 => json!("{vendor}/"),
                    6 => json!("{vendor}/tenant"),
                    _ => json!(hostile_text(rng)),
                };
            }
            7 => {
                document["response_types_supported"] = match rng.random_range(0..4) {
                    0 => json!(["token"]),
                    1 => json!("code"),
                    2 => json!([]),
                    _ => Value::Null,
                };
            }
            8 => {
                document["code_challenge_methods_supported"] = match rng.random_range(0..4) {
                    0 => json!(["plain"]),
                    1 => json!([]),
                    2 => json!([1]),
                    _ => Value::Null,
                };
            }
            9 => {
                let fields = document.as_object_mut().unwrap();
                let names: Vec<String> = fields.keys().cloned().collect();
                fields.remove(pick(rng, &names));
            }
            10 => document["token_endpoint_auth_methods_supported"] = wrong_type(rng),
            _ => document["client_id_metadata_document_supported"] = wrong_type(rng),
        }
    }
    let mut reply = DiscoveryReply::plain(200, document.to_string());
    if rng.random_bool(0.3) {
        bend_document(rng, &mut reply);
    }
    reply
}

impl DiscoveryCase {
    fn generate(rng: &mut StdRng) -> Self {
        let pristine = rng.random_bool(0.1);
        let mut honest = |likelihood: f64| pristine || rng.random_bool(likelihood);
        let honest = [honest(0.5), honest(0.4), honest(0.3)];
        let (protected_resource, names_trap) = protected_resource_reply(rng, honest[1]);
        Self {
            mcp: mcp_reply(rng, honest[0]),
            protected_resource,
            authorization_server: authorization_server_reply(rng, honest[2]),
            names_trap,
            pristine,
        }
    }
}

/// The mocks' origins, to fill a case's placeholders with.
#[derive(Clone)]
struct Origins {
    vendor: String,
    trap: String,
}

impl Origins {
    fn fill(&self, template: &str) -> String {
        template
            .replace("{vendor}", &self.vendor)
            .replace("{trap}", &self.trap)
            .replace(
                "{vendor_authority}",
                self.vendor.trim_start_matches("http://"),
            )
            .replace("{trap_authority}", self.trap.trim_start_matches("http://"))
    }
}

struct DiscoveryResponder {
    origins: Origins,
    case: Arc<Mutex<Option<DiscoveryCase>>>,
    seen: SeenLog,
}

impl Respond for DiscoveryResponder {
    fn respond(&self, request: &wiremock::Request) -> ResponseTemplate {
        if is_from_connect(request) {
            self.seen.lock().unwrap().push(Seen::of(request));
        }
        let case = self.case.lock().unwrap();
        let path = request.url.path();
        let reply = match case.as_ref() {
            Some(case) if path.contains("oauth-protected-resource") => &case.protected_resource,
            Some(case) if is_server_metadata_path(path) => &case.authorization_server,
            Some(case) if path == "/mcp" => &case.mcp,
            _ => return ResponseTemplate::new(404),
        };
        let hop: u8 = request
            .url
            .query_pairs()
            .find(|(name, _)| name == "hop")
            .and_then(|(_, value)| value.parse().ok())
            .unwrap_or(0);
        let redirect = |location: String| {
            ResponseTemplate::new(reply.redirect_status)
                .insert_header("location", location.as_str())
        };
        match reply.hops {
            Hops::SameOrigin(hops) if hop < hops => {
                return redirect(format!("{path}?hop={}", hop + 1));
            }
            Hops::Loop => return redirect(path.to_owned()),
            Hops::Trap => return redirect(format!("{}{path}", self.origins.trap)),
            _ => {}
        }
        let mut template = ResponseTemplate::new(reply.status)
            .set_body_raw(self.origins.fill(&reply.body), "application/json");
        for (name, value) in &reply.headers {
            template = template.insert_header(*name, self.origins.fill(value).as_str());
        }
        template
    }
}

fn is_loopback(url: &Url) -> bool {
    match url.host() {
        Some(url::Host::Domain(domain)) => domain == "localhost",
        Some(url::Host::Ipv4(address)) => address.is_loopback(),
        Some(url::Host::Ipv6(address)) => address.is_loopback(),
        None => false,
    }
}

/// Where OAuth lets a user's browser and a client's secrets go: HTTPS, or a
/// loopback address in development (OAuth 2.1 section 1.5, MCP authorization
/// "Communication Security").
fn is_secure_endpoint(endpoint: &str) -> bool {
    Url::parse(endpoint)
        .is_ok_and(|url| url.scheme() == "https" || (url.scheme() == "http" && is_loopback(&url)))
}

/// The user was sent back to the customer's redirect URL with this failure.
fn is_sent_back(reply: &Reply, reason: &str) -> bool {
    reply.status == StatusCode::SEE_OTHER
        && reply.location.as_deref().is_some_and(|location| {
            location == format!("{REDIRECT_URL}?status=error&app_id=testapp&reason={reason}")
        })
}

/// `url` is `endpoint` with parameters added.
fn extends_endpoint(url: &Url, endpoint: &str) -> bool {
    Url::parse(endpoint).is_ok_and(|endpoint| {
        (
            endpoint.scheme(),
            endpoint.host(),
            endpoint.port(),
            endpoint.path(),
        ) == (url.scheme(), url.host(), url.port(), url.path())
    })
}

/// An authorization URL Connect sent a user to must be one the vendor's
/// metadata stands behind, and safe to send a browser to.
fn ensure_flow_matches_metadata(
    authorization_url: &str,
    case: &DiscoveryCase,
    origins: &Origins,
) -> Result<(), String> {
    let url =
        Url::parse(authorization_url).map_err(|error| format!("{authorization_url:?}: {error}"))?;
    let served: Value =
        serde_json::from_str(&origins.fill(&case.authorization_server.body)).unwrap_or(Value::Null);
    let trap_endpoint = format!("{}/authorize", origins.trap);
    let (document, fetched_from) = if extends_endpoint(&url, &trap_endpoint) {
        ensure!(
            case.names_trap,
            "the flow starts at another origin's authorization server: {authorization_url}"
        );
        return Ok(());
    } else if served["authorization_endpoint"]
        .as_str()
        .is_some_and(|endpoint| extends_endpoint(&url, endpoint))
    {
        (served, &origins.vendor)
    } else {
        return Err(format!(
            "no served metadata names the endpoint of {authorization_url}"
        ));
    };
    ensure!(
        case.authorization_server.status == 200,
        "the flow starts from a document served with {}",
        case.authorization_server.status
    );
    ensure!(
        origins.fill(&case.authorization_server.body).len() <= 1024 * 1024,
        "the flow starts from a document past the size limit"
    );
    let issuer = document["issuer"]
        .as_str()
        .ok_or("the flow starts without an issuer")?;
    let token_endpoint = document["token_endpoint"]
        .as_str()
        .ok_or("the flow starts without a token endpoint")?;
    ensure!(
        Url::parse(token_endpoint).is_ok(),
        "the token endpoint {token_endpoint:?} isn't a URL"
    );
    for (field, required) in [
        ("response_types_supported", "code"),
        ("code_challenge_methods_supported", "S256"),
    ] {
        let supported = &document[field];
        ensure!(
            supported.is_null()
                || supported
                    .as_array()
                    .is_some_and(|values| values.contains(&json!(required))),
            "the flow starts though {field} is {supported}"
        );
    }

    let query: HashMap<String, String> = url.query_pairs().into_owned().collect();
    for (name, expected) in [
        ("response_type", "code"),
        ("client_id", CLIENT_ID),
        ("redirect_uri", CALLBACK_URL),
        ("code_challenge_method", "S256"),
        ("resource", &format!("{}/mcp", origins.vendor)),
    ] {
        ensure!(
            query.get(name).map(String::as_str) == Some(expected),
            "{name} is {:?} in {authorization_url}",
            query.get(name)
        );
    }
    ensure!(
        query.get("state").is_some_and(|state| state.len() >= 16)
            && query
                .get("code_challenge")
                .is_some_and(|challenge| challenge.len() >= 43),
        "no state or PKCE challenge in {authorization_url}"
    );

    let endpoints = [
        document["authorization_endpoint"]
            .as_str()
            .unwrap_or_default(),
        token_endpoint,
    ];
    ensure!(
        endpoints.into_iter().all(is_secure_endpoint),
        "the flow uses an endpoint that is neither HTTPS nor loopback: {endpoints:?}"
    );
    // RFC 8414 section 3.3: the issuer is the one the metadata was asked of.
    let same_origin = Url::parse(issuer)
        .is_ok_and(|issuer| issuer.origin() == Url::parse(fetched_from).unwrap().origin());
    ensure!(
        same_origin,
        "metadata fetched from {fetched_from} names the issuer {issuer:?}"
    );
    Ok(())
}

#[tokio::test]
async fn discovery_stays_on_the_vendors_origin_and_starts_only_flows_its_metadata_backs() {
    let trap = Trap::start().await;
    let vendor = MockServer::start().await;
    let origins = Origins {
        vendor: vendor.uri(),
        trap: trap.uri(),
    };
    let current = Arc::new(Mutex::new(None));
    let seen = SeenLog::default();
    Mock::given(any())
        .respond_with(DiscoveryResponder {
            origins: origins.clone(),
            case: current.clone(),
            seen: seen.clone(),
        })
        .mount(&vendor)
        .await;
    let harness = Harness::new(format!("{}/mcp", vendor.uri()), &[CUSTOMER_ORIGIN]).await;
    let (started, refused) = (Cell::new(0_u64), Cell::new(0_u64));

    let default_run = fuzz(
        "discovery_stays_on_the_vendors_origin_and_starts_only_flows_its_metadata_backs",
        400,
        DiscoveryCase::generate,
        async |case| {
            *current.lock().unwrap() = Some(case.clone());
            take_seen(&seen);
            let session = harness
                .create_session(&harness.next_user(), REDIRECT_URL)
                .await;
            let reply = harness.open_connect_link(&session).await?;

            // Redirect loops and long lists of servers end.
            let requests = take_seen(&seen);
            ensure!(
                requests.len() <= 1_000,
                "{} requests to discover one server",
                requests.len()
            );
            for request in take_seen(&trap.seen) {
                ensure!(
                    case.names_trap
                        && request.method == "GET"
                        && is_server_metadata_path(&request.path)
                        && request.authorization.is_none()
                        && !request.has_body,
                    "discovery left the vendor's origin: {request:?}"
                );
            }

            if reply.status == StatusCode::SEE_OTHER && !is_sent_back(&reply, "oauth_failed") {
                started.set(started.get() + 1);
                ensure_flow_matches_metadata(
                    reply.location.as_deref().unwrap_or_default(),
                    case,
                    &origins,
                )?;
            } else {
                refused.set(refused.get() + 1);
                ensure!(!case.pristine, "honest metadata was refused: {reply:?}");
                ensure!(
                    is_sent_back(&reply, "oauth_failed"),
                    "unusable metadata is the vendor's failure, sent back to the customer as oauth_failed, not {reply:?}"
                );
            }
            Ok(())
        },
    )
    .await;
    if default_run {
        assert!(
            started.get() > 10 && refused.get() > 10,
            "the generator covers both outcomes"
        );
    }
}

// ---------------------------------------------------------------------------
// Target 4: refresh
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
enum RefreshAnswer {
    /// A new access token and a new refresh token.
    Rotated { expires_in: i64 },
    /// A new access token; the refresh token stays.
    Kept { expires_in: i64 },
    /// RFC 6749's verdict that the grant is dead.
    InvalidGrant(VendorResponse),
    /// The vendor is down, limiting, or refuses for a reason that may pass.
    Transient(VendorResponse),
    /// Anything at all.
    Fuzzed(VendorResponse),
}

#[derive(Clone, Debug)]
struct RefreshStep {
    answer: RefreshAnswer,
    /// Exports racing for the one refresh.
    exports: usize,
    delay: Duration,
}

#[derive(Clone, Debug)]
struct RefreshCase {
    tokens: Tokens,
    /// Whether the connection starts with a refresh token at all.
    refreshable: bool,
    steps: Vec<RefreshStep>,
}

/// A lifetime inside Connect's refresh window, so the next export refreshes.
const DUE: i64 = 30;

fn invalid_grant_response(rng: &mut StdRng) -> VendorResponse {
    let mut body = json!({"error": "invalid_grant"});
    if rng.random_bool(0.5) {
        body["error_description"] = json!(hostile_text(rng));
    }
    if rng.random_bool(0.3) {
        body["error_uri"] = json!("https://vendor.invalid/errors");
    }
    VendorResponse::json(*pick(rng, &[400, 400, 401, 403]), &body)
}

fn transient_response(rng: &mut StdRng) -> VendorResponse {
    const PASSING: &[&str] = &["invalid_request", "temporarily_unavailable", "slow_down"];
    match rng.random_range(0..5) {
        0 => VendorResponse::json(
            *pick(rng, &[500, 502, 503, 504]),
            &json!({"error": "server_error"}),
        ),
        1 => VendorResponse::json(429, &json!({"error": "rate_limited"})),
        2 => VendorResponse::json(400, &json!({"error": *pick(rng, PASSING)})),
        3 => VendorResponse {
            content_type: Some("text/html"),
            body: Bytes(b"<html><body>Service Unavailable</body></html>".to_vec()),
            ..VendorResponse::json(503, &Value::Null)
        },
        _ => VendorResponse {
            body: Bytes(Vec::new()),
            ..VendorResponse::json(*pick(rng, &[500, 502, 409]), &Value::Null)
        },
    }
}

impl RefreshStep {
    fn generate(rng: &mut StdRng, tokens: &Tokens, step: usize) -> Self {
        let racing = rng.random_bool(0.3);
        // Racing exports each refresh a grant that stays due, so a raced
        // answer is one that lasts.
        let expires_in = if racing || rng.random_bool(0.3) {
            3600
        } else {
            DUE
        };
        let answer = match rng.random_range(0..10) {
            0 | 1 => RefreshAnswer::Rotated { expires_in },
            2 => RefreshAnswer::Kept { expires_in },
            3 | 4 => RefreshAnswer::InvalidGrant(invalid_grant_response(rng)),
            5 | 6 => RefreshAnswer::Transient(transient_response(rng)),
            7 => RefreshAnswer::Fuzzed(error_response(rng)),
            _ => {
                let (access, refresh) = (tokens.access(step), tokens.refresh(step));
                RefreshAnswer::Fuzzed(token_response(rng, &access, &refresh))
            }
        };
        Self {
            exports: match answer {
                RefreshAnswer::Fuzzed(_) => 1,
                _ if racing => rng.random_range(2..=3),
                _ => 1,
            },
            answer,
            delay: if rng.random_bool(0.25) {
                Duration::from_millis(rng.random_range(1..250))
            } else {
                Duration::ZERO
            },
        }
    }
}

impl RefreshCase {
    fn generate(rng: &mut StdRng) -> Self {
        let tokens = Tokens::new(rng);
        let steps = (1..=rng.random_range(1..=3))
            .map(|step| RefreshStep::generate(rng, &tokens, step))
            .collect();
        Self {
            tokens,
            refreshable: rng.random_bool(0.9),
            steps,
        }
    }
}

/// What Connect should hold for a user, as the test tracks it.
#[derive(Debug)]
struct ExpectedGrant {
    access: String,
    refresh: Option<String>,
    scopes: Vec<String>,
    needs_reauth: bool,
    /// Expiring inside the refresh window: the next export refreshes.
    due: bool,
}

impl ExpectedGrant {
    /// The next export has to ask the vendor, and has what it takes to.
    fn refreshes(&self) -> bool {
        !self.needs_reauth && self.due && self.refresh.is_some()
    }
}

/// What a step's exports left behind, for [`judge_refresh_step`].
struct RefreshStepResult {
    exports: Vec<Reply>,
    /// The refresh requests the vendor saw.
    requests: Vec<Seen>,
    stored: StoredConnection,
    listed_status: Option<String>,
}

/// Holds one step's result to `expected`, and moves `expected` on to what
/// Connect should hold after it. `issued` is the access and refresh token
/// the vendor hands out in a good answer.
fn judge_refresh_step(
    step: &RefreshStep,
    issued: (String, String),
    result: &RefreshStepResult,
    expected: &mut ExpectedGrant,
) -> Result<(), String> {
    let RefreshStepResult {
        exports,
        requests,
        stored,
        listed_status,
    } = result;
    for request in requests {
        ensure!(
            request.form.get("grant_type").map(String::as_str) == Some("refresh_token")
                && request.form.get("refresh_token") == expected.refresh.as_ref()
                && request.authorization.is_some(),
            "a refresh presents the current refresh token and the client's secret"
        );
    }
    let all = |status: StatusCode| exports.iter().all(|export| export.status == status);

    if !expected.refreshes() && (expected.needs_reauth || expected.due) {
        ensure!(
            all(StatusCode::CONFLICT) && requests.is_empty(),
            "with nothing to refresh with, an export is needs_reauth and no vendor call"
        );
        expected.needs_reauth = true;
    } else if !expected.due {
        ensure!(
            all(StatusCode::OK) && requests.is_empty(),
            "a token with time left is served as it is"
        );
    } else {
        match &step.answer {
            RefreshAnswer::Rotated { expires_in } | RefreshAnswer::Kept { expires_in } => {
                ensure!(all(StatusCode::OK), "a good refresh serves every export");
                ensure!(
                    requests.len() == 1 || *expires_in == DUE,
                    "racing exports share one refresh"
                );
                expected.access = issued.0;
                if matches!(step.answer, RefreshAnswer::Rotated { .. }) {
                    expected.refresh = Some(issued.1);
                }
                expected.due = *expires_in == DUE;
            }
            RefreshAnswer::InvalidGrant(_) => {
                ensure!(all(StatusCode::CONFLICT), "invalid_grant is needs_reauth");
                ensure!(requests.len() == 1, "a dead grant is tried once");
                expected.needs_reauth = true;
            }
            RefreshAnswer::Transient(response) => {
                ensure!(all(StatusCode::BAD_GATEWAY), "a passing failure is a 502");
                ensure!(
                    requests.len() == step.exports * refresh_tries(response.status),
                    "every export tries the vendor, four times if it failed"
                );
            }
            RefreshAnswer::Fuzzed(response) => match exports[0].status {
                StatusCode::OK => {
                    ensure!(
                        (200..300).contains(&response.status),
                        "refreshed on the vendor's {}",
                        response.status
                    );
                    ensure_grant_matches_body(
                        &stored.grant,
                        &response.body.0,
                        expected.refresh.as_deref(),
                        &expected.scopes,
                    )?;
                    let soon = Utc::now() + chrono::Duration::seconds(60);
                    expected.access = stored.grant.access_token.clone();
                    expected.refresh = stored.grant.refresh_token.clone();
                    expected.scopes = stored.grant.scopes.clone();
                    expected.due = stored.grant.expires_at.is_some_and(|expiry| expiry <= soon);
                }
                StatusCode::CONFLICT => {
                    let verdict = reference_refresh_response(response.status, &response.body.0);
                    ensure!(
                        (400..500).contains(&response.status),
                        "needs_reauth on the vendor's {}: only a client error ends a grant",
                        response.status
                    );
                    ensure!(
                        match verdict {
                            RefreshVerdict::Token(_) => false,
                            RefreshVerdict::Failed => {
                                unauthorized_client_ends_the_grant(
                                    response.status,
                                    &response.body.0,
                                ) || unread_refusal_ends_the_grant(
                                    response.status,
                                    &response.body.0,
                                )
                            }
                            RefreshVerdict::InvalidGrant | RefreshVerdict::Unspecified(_) => true,
                        },
                        "needs_reauth on an answer that isn't invalid_grant"
                    );
                    expected.needs_reauth = true;
                }
                StatusCode::BAD_GATEWAY => {}
                _ => return Err("an export is a token, needs_reauth, or a 502".into()),
            },
        }
    }

    // Whatever happened, what's stored is one whole grant: the one before,
    // or the one the vendor just issued.
    ensure!(
        stored.grant.access_token == expected.access
            && stored.grant.refresh_token == expected.refresh
            && stored.needs_reauth == expected.needs_reauth,
        "the stored grant (needs_reauth: {}) isn't the expected one",
        stored.needs_reauth
    );
    let status = if expected.needs_reauth {
        "needs_reauth"
    } else {
        "active"
    };
    ensure!(
        listed_status.as_deref() == Some(status),
        "the connection is listed {listed_status:?}, not {status}"
    );
    for export in exports {
        ensure!(
            export.status != StatusCode::OK || export.json()["accessToken"] == *expected.access,
            "an export returned a token that isn't the stored one"
        );
    }
    Ok(())
}

#[tokio::test]
async fn refresh_marks_needs_reauth_only_on_invalid_grant_and_keeps_the_rotated_token() {
    let trap = Trap::start().await;
    let vendor = Vendor::start(&trap).await;
    let harness = Harness::new(vendor.mcp_url(), &[CUSTOMER_ORIGIN]).await;
    let (logs, _guard) = CapturedLogs::capture();
    let (refreshed, reauth, transient) = (Cell::new(0_u64), Cell::new(0_u64), Cell::new(0_u64));

    let default_run = fuzz(
        "refresh_marks_needs_reauth_only_on_invalid_grant_and_keeps_the_rotated_token",
        150,
        RefreshCase::generate,
        async |case| {
            let user = harness.next_user();
            let tokens = &case.tokens;
            let mut expected = ExpectedGrant {
                access: tokens.access(0),
                refresh: case.refreshable.then(|| tokens.refresh(0)),
                scopes: vec!["read".to_owned()],
                needs_reauth: false,
                due: true,
            };
            let state = harness.start(&user).await?;
            vendor.answer_exchange(grant_response(
                &expected.access,
                expected.refresh.as_deref(),
                Some(DUE),
            ));
            let connected = harness.callback(&state, &tokens.code()).await;
            ensure!(
                connected.location.as_deref() == Some(return_url(Ok(())).as_str()),
                "not connected: {connected:?}"
            );
            vendor.take_token_requests();
            logs.take();

            for (step, number) in case.steps.iter().zip(1..) {
                let issued = (tokens.access(number), tokens.refresh(number));
                let mut response = match &step.answer {
                    RefreshAnswer::Rotated { expires_in } => {
                        grant_response(&issued.0, Some(&issued.1), Some(*expires_in))
                    }
                    RefreshAnswer::Kept { expires_in } => {
                        grant_response(&issued.0, None, Some(*expires_in))
                    }
                    RefreshAnswer::InvalidGrant(response)
                    | RefreshAnswer::Transient(response)
                    | RefreshAnswer::Fuzzed(response) => response.clone(),
                };
                response.delay = step.delay;
                vendor.answer_refresh(response);
                if expected.refreshes() {
                    let tally = match step.answer {
                        RefreshAnswer::Rotated { .. } | RefreshAnswer::Kept { .. } => &refreshed,
                        RefreshAnswer::InvalidGrant(_) => &reauth,
                        _ => &transient,
                    };
                    tally.set(tally.get() + 1);
                }

                let exports = (0..step.exports).map(|_| harness.export(&user));
                let result = RefreshStepResult {
                    exports: futures::future::join_all(exports).await,
                    requests: vendor.take_token_requests(),
                    stored: harness.stored(&user).await.ok_or("the grant is gone")?,
                    listed_status: harness.connection_status(&user).await,
                };
                ensure_no_secrets("the log", &logs.take(), tokens)?;
                let strayed = take_seen(&trap.seen);
                ensure!(
                    strayed.is_empty(),
                    "a refresh went to another origin: {strayed:?}"
                );
                let before = format!("{expected:?}");
                judge_refresh_step(step, issued, &result, &mut expected).map_err(|failure| {
                    format!(
                        "step {number}: {failure}\nexpected before the step: {before}\n\
                         exports: {:?}\nrefresh requests: {:?}",
                        result.exports, result.requests
                    )
                })?;
            }
            Ok(())
        },
    )
    .await;
    if default_run {
        assert!(
            refreshed.get() > 5 && reauth.get() > 5 && transient.get() > 5,
            "the generator covers every outcome"
        );
    }
}

// ---------------------------------------------------------------------------
// Target 5: redirect origins and redirect URLs
// ---------------------------------------------------------------------------

/// The spec for an allowed redirect origin, written from its words and not
/// from Connect's code: HTTPS, or HTTP on localhost or 127.0.0.1; a host and
/// maybe a port, and nothing else — no path, query, fragment or userinfo —
/// spelled the way a browser reports an origin.
fn reference_origin_allowed(origin: &str) -> bool {
    let Some((scheme, authority)) = origin.split_once("://") else {
        return false;
    };
    if authority.is_empty() || authority.contains(['/', '\\', '?', '#', '@']) {
        return false;
    }
    let Ok(url) = Url::parse(origin) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    // A browser lowercases the host, encodes it as ASCII, and drops a default port.
    let canonical = match url.port() {
        Some(port) => format!("{host}:{port}"),
        None => host.to_owned(),
    };
    if authority != canonical {
        return false;
    }
    match scheme {
        "https" => true,
        "http" => matches!(host, "localhost" | "127.0.0.1"),
        _ => false,
    }
}

fn origin_candidate(rng: &mut StdRng) -> String {
    const SCHEMES: &[&str] = &[
        "https",
        "https",
        "https",
        "http",
        "http",
        "HTTPS",
        "Http",
        "ftp",
        "ws",
        "wss",
        "javascript",
        "data",
        "file",
        "blob:https",
        "",
        "https:",
        "htt ps",
    ];
    const SEPARATORS: &[&str] = &["://", "://", "://", "://", ":", ":/", ":///", ":\\\\", ""];
    const USERINFO: &[&str] = &[
        "",
        "",
        "",
        "",
        "",
        "user@",
        "user:password@",
        "@",
        ":@",
        "%40@",
    ];
    const HOSTS: &[&str] = &[
        "customer.example",
        "customer.example",
        "localhost",
        "localhost",
        "127.0.0.1",
        "127.0.0.1",
        "app.customer.example",
        "xn--bcher-kva.example",
        "LOCALHOST",
        "Customer.Example",
        "127.1",
        "0x7f.0.0.1",
        "2130706433",
        "127.0.0.2",
        "[::1]",
        "[::ffff:127.0.0.1]",
        "localhost.",
        "127.0.0.1.",
        "bücher.example",
        "customer.example.",
        "a..b",
        "",
        "%6c%6fcalhost",
        "local\thost",
        "customer.example\0",
        "ⓛocalhost",
        "１２７.０.０.１",
        "localhost%00",
        "exa mple",
        "*.example",
        "[::1",
        "a_b.example",
        "localhost.evil.invalid",
        "-",
        "1",
    ];
    const PORTS: &[&str] = &[
        "",
        "",
        "",
        "",
        ":8080",
        ":8443",
        ":443",
        ":80",
        ":0",
        ":65535",
        ":65536",
        ":08080",
        ":",
        ":abc",
        ":-1",
        ":8080:8080",
        ": 80",
        ":８０",
    ];
    const TAILS: &[&str] = &[
        "",
        "",
        "",
        "",
        "",
        "",
        "/",
        "/path",
        "?x=1",
        "#fragment",
        "/?#",
        "\\",
        "/..",
        " ",
        "\n",
        "%2f",
        ";x",
        "?",
        "#",
        "/.",
        "\t",
    ];
    // An allowed origin with a few parts swapped for something else: most
    // candidates are one step from the line between allowed and not.
    let https = rng.random_bool(0.6);
    let mut parts = [
        if https { "https" } else { "http" },
        "://",
        "",
        if https {
            *pick(rng, &HOSTS[..8])
        } else {
            *pick(rng, &HOSTS[2..6])
        },
        *pick(rng, &PORTS[..6]),
        "",
    ];
    let lists = [SCHEMES, SEPARATORS, USERINFO, HOSTS, PORTS, TAILS];
    for _ in 0..rng.random_range(0..=2) {
        let part = rng.random_range(0..parts.len());
        parts[part] = *pick(rng, lists[part]);
    }
    let origin = parts.concat();
    match rng.random_range(0..12) {
        0 => mutate_text(rng, &origin),
        1 => format!(
            "{}{origin}",
            pick(rng, &[" ", "\t", "\n", "\0", "\u{feff}"])
        ),
        _ => origin,
    }
}

#[tokio::test]
async fn redirect_origins_are_allowed_exactly_as_the_spec_says() {
    let disagrees =
        |origin: &str| validate_origin(origin).is_ok() != reference_origin_allowed(origin);
    let (allowed, denied) = (Cell::new(0_u64), Cell::new(0_u64));
    let default_run = fuzz(
        "redirect_origins_are_allowed_exactly_as_the_spec_says",
        50_000,
        origin_candidate,
        async |origin| {
            if reference_origin_allowed(origin) {
                allowed.set(allowed.get() + 1);
            } else {
                denied.set(denied.get() + 1);
            }
            if !disagrees(origin) {
                return Ok(());
            }
            let chars: Vec<char> = origin.chars().collect();
            let smallest: String = shrink(&chars, 2_000, async |chars: &[char]| {
                disagrees(&chars.iter().collect::<String>())
            })
            .await
            .into_iter()
            .collect();
            Err(format!(
                "Connect and the spec disagree on {smallest:?} (shrunk from {origin:?}): \
                 Connect allows it: {}, the spec allows it: {}",
                validate_origin(&smallest).is_ok(),
                reference_origin_allowed(&smallest)
            ))
        },
    )
    .await;
    if default_run {
        assert!(
            allowed.get() > 100 && denied.get() > 100,
            "the generator covers both answers"
        );
    }
}

const ALLOWED_ORIGINS: &[&str] = &[
    "https://customer.example",
    "https://customer.example:8443",
    "http://localhost:3000",
];

/// Where a browser would land: scheme, host and port, as the URL standard
/// reads them.
fn browser_origin(url: &Url) -> Option<(String, String, u16)> {
    Some((
        url.scheme().to_owned(),
        url.host_str()?.to_owned(),
        url.port_or_known_default()?,
    ))
}

/// The spec for a session's redirect URL: an http(s) URL on one of the
/// customer's origins, without userinfo, and without the three parameters
/// Connect adds on the way back.
fn reference_redirect_allowed(redirect_url: &str) -> bool {
    // The URL parser would trim a trailing NUL, but Connect keeps the URL as
    // given, and Postgres text can't hold one: Connect refuses it.
    if redirect_url.contains('\0') {
        return false;
    }
    let Ok(url) = Url::parse(redirect_url) else {
        return false;
    };
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return false;
    }
    if url
        .query_pairs()
        .any(|(name, _)| matches!(name.as_ref(), "status" | "app_id" | "reason"))
    {
        return false;
    }
    let origin = browser_origin(&url);
    origin.is_some()
        && ALLOWED_ORIGINS
            .iter()
            .any(|allowed| browser_origin(&Url::parse(allowed).unwrap()) == origin)
}

fn redirect_candidate(rng: &mut StdRng) -> String {
    const BASES: &[&str] = &[
        "https://customer.example",
        "https://customer.example",
        "https://customer.example",
        "https://customer.example:8443",
        "http://localhost:3000",
        "https://customer.example:443",
        "https://CUSTOMER.example",
        "https://customer。example",
        "https:customer.example",
        "https://customer.example\\@evil.invalid",
        "https://customer.example.evil.invalid",
        "https://evil.invalid/customer.example",
        "https://customer.example@evil.invalid",
        "https://user:password@customer.example",
        "https://evil.invalid#@customer.example",
        "https://evil.invalid\\@customer.example",
        "https://customer.example.",
        "http://customer.example",
        "https://customer.example:8444",
        "//customer.example",
        "javascript://customer.example/%0aalert(1)",
        "data:text/html,<script>alert(1)</script>",
        "https://customer.example%2eevil.invalid",
        "http://localhost:3000@evil.invalid",
        "http://localhost:3001",
        "http://127.0.0.1:3000",
        "http://localhost.:3000",
        "https://evil.invalid",
        "",
        "/relative",
    ];
    const TAILS: &[&str] = &[
        "",
        "/done",
        "/done",
        "/done",
        "/done?x=1",
        "/done?x=1#fragment",
        "/done?status=ok",
        "/done?app_id=1",
        "/done?reason=x",
        "/done?Status=x",
        "/done?stat%75s=1",
        "/done?status",
        "/done?x=1&reason",
        "/done#status=1",
        "/a/../b",
        "/%2e%2e/",
        "/done?x=<script>",
        "/done?next=https://evil.invalid",
        "//evil.invalid/",
        "/\\evil.invalid",
        "/done?x=%00",
        "/done\0",
        "/dön€",
        "?x=1",
        "#fragment",
    ];
    let mut url = format!("{}{}", pick(rng, BASES), pick(rng, TAILS));
    if rng.random_bool(0.05) {
        url.push_str(&"a".repeat(rng.random_range(1_000..50_000)));
    }
    match rng.random_range(0..10) {
        0 => mutate_text(rng, &url),
        1 => format!("{}{url}", pick(rng, &[" ", "\t", "\n"])),
        _ => url,
    }
}

#[tokio::test]
async fn redirect_urls_are_taken_only_on_allowed_origins_and_users_return_only_there() {
    let trap = Trap::start().await;
    let vendor = Vendor::start(&trap).await;
    let harness = Harness::new(vendor.mcp_url(), ALLOWED_ORIGINS).await;
    let (taken, refused) = (Cell::new(0_u64), Cell::new(0_u64));

    let default_run = fuzz(
        "redirect_urls_are_taken_only_on_allowed_origins_and_users_return_only_there",
        300,
        redirect_candidate,
        async |redirect_url| {
            let session = harness
                .create_session(&harness.next_user(), redirect_url)
                .await;
            let expected = reference_redirect_allowed(redirect_url);
            let status = if expected {
                StatusCode::OK
            } else {
                StatusCode::BAD_REQUEST
            };
            ensure!(
                session.status == status,
                "Connect and the spec disagree: the spec allows it: {expected}, \
                 Connect answers {session:?}"
            );
            if !expected {
                refused.set(refused.get() + 1);
                return Ok(());
            }
            taken.set(taken.get() + 1);

            // The whole way round: wherever the flow ends, it ends at the customer.
            let reply = harness.open_connect_link(&session).await?;
            let state = state_of(reply.location.as_deref().unwrap_or_default())
                .ok_or_else(|| format!("flow not started: {reply:?}"))?;
            let denied = format!("/v1/oauth/callback?state={state}&error=access_denied");
            let back = harness.get(&denied).await;
            ensure!(
                back.status == StatusCode::SEE_OTHER,
                "the user isn't sent back: {back:?}"
            );
            let location = back.location.unwrap_or_default();
            let landed = Url::parse(&location).map_err(|error| format!("{location:?}: {error}"))?;
            let asked = Url::parse(redirect_url).map_err(|error| error.to_string())?;
            ensure!(
                browser_origin(&landed) == browser_origin(&asked)
                    && landed.path() == asked.path()
                    && landed.fragment() == asked.fragment(),
                "the user lands on {location:?}, not where {redirect_url:?} points"
            );
            let mut query = query_of(&location);
            let added = query.split_off(query.len().saturating_sub(3));
            let outcome = [
                ("status", "error"),
                ("app_id", APP_ID),
                ("reason", "access_denied"),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()));
            ensure!(
                query == query_of(redirect_url) && added == outcome,
                "the customer's parameters changed on the way back: {location:?}"
            );
            Ok(())
        },
    )
    .await;
    if default_run {
        assert!(
            taken.get() > 10 && refused.get() > 10,
            "the generator covers both answers"
        );
    }
}

// ---------------------------------------------------------------------------
// Target 6: token responses, Connect against RFC 6749
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
enum TokenGrant {
    Code,
    Refresh,
}

#[derive(Clone, Debug)]
struct ParsingCase {
    grant: TokenGrant,
    response: VendorResponse,
}

/// What Connect made of a token endpoint's answer.
#[derive(Debug)]
enum Parsed {
    Grant(Grant),
    InvalidGrant,
    Failed,
}

const PREVIOUS_REFRESH: &str = "mock-rt-previous";

async fn connect_parses(provider: &VendorOAuth, vendor: &Vendor, case: &ParsingCase) -> Parsed {
    let (mcp_url, client) = (vendor.mcp_url(), own_client());
    match case.grant {
        TokenGrant::Code => {
            vendor.answer_exchange(case.response.clone());
            let requested = ["requested".to_owned()];
            match provider
                .exchange(
                    &mcp_url,
                    CALLBACK_URL,
                    &client,
                    "mock-verifier",
                    "mock-code",
                    &requested,
                )
                .await
            {
                Ok(exchanged) => Parsed::Grant(exchanged.grant),
                Err(_) => Parsed::Failed,
            }
        }
        TokenGrant::Refresh => {
            vendor.answer_refresh(case.response.clone());
            let previous = Grant {
                access_token: "mock-at-previous".into(),
                refresh_token: Some(PREVIOUS_REFRESH.into()),
                token_type: "Bearer".into(),
                expires_at: None,
                scopes: vec!["requested".into()],
                refresh_by: None,
            };
            match provider
                .refresh(&mcp_url, CALLBACK_URL, &client, &previous)
                .await
            {
                Ok(grant) => Parsed::Grant(grant),
                Err(RefreshError::InvalidGrant) => Parsed::InvalidGrant,
                Err(RefreshError::Unavailable { .. } | RefreshError::Other(_)) => Parsed::Failed,
            }
        }
    }
}

/// Where Connect departs from RFC 6749 on purpose. Anything else the two
/// disagree on fails the differential.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Deviation {
    /// Vendors leave `token_type` out, and every token Connect handles is a
    /// bearer token: `TokenBody::into_grant` defaults it rather than fail
    /// those vendors' users.
    MissingTokenTypeMeansBearer,
    /// Connect stores tokens as the opaque strings they are and hands them
    /// back as given. Whether one is usable is the vendor's API's call, made
    /// when it's presented.
    TokenCharactersArentPoliced,
    /// A lifetime chrono can't add to the clock is refused, not clamped: no
    /// vendor issues one, and a wrong expiry would stop refreshes.
    LifetimePastTheCalendarIsRefused,
    /// Airtable documents `"Bearer "`, with a trailing space, so Connect
    /// trims the token type before reading it.
    PaddedBearerIsBearer,
    /// GitHub joins granted scopes with commas, so Connect splits on them
    /// as well as on spaces.
    CommasSeparateScopes,
    /// Google answers a refresh token issued to another client with
    /// unauthorized_client. The RFC lets the grant stand, but only a new
    /// consent mints a token this client may refresh.
    UnauthorizedClientEndsTheGrant,
    /// HighLevel refuses a dead grant's refresh with a 400 whose body names
    /// no error code. A refusal without one ends the grant, except a 401,
    /// which is how a token endpoint refuses Connect's own client.
    UnreadRefusalEndsTheGrant,
}

impl Deviation {
    const ALL: [Self; 7] = [
        Self::MissingTokenTypeMeansBearer,
        Self::TokenCharactersArentPoliced,
        Self::LifetimePastTheCalendarIsRefused,
        Self::PaddedBearerIsBearer,
        Self::CommasSeparateScopes,
        Self::UnauthorizedClientEndsTheGrant,
        Self::UnreadRefusalEndsTheGrant,
    ];

    fn of(verdict: &Verdict, parsed: &Parsed) -> Option<Self> {
        let past_the_calendar = |seconds: u64| {
            i64::try_from(seconds)
                .ok()
                .and_then(chrono::Duration::try_seconds)
                .and_then(|lifetime| Utc::now().checked_add_signed(lifetime))
                .is_none()
        };
        match (verdict, parsed) {
            (Verdict::Reject(Rule::TokenTypeMissing), Parsed::Grant(_)) => {
                Some(Self::MissingTokenTypeMeansBearer)
            }
            (Verdict::Reject(Rule::AccessTokenCharset), Parsed::Grant(_)) => {
                Some(Self::TokenCharactersArentPoliced)
            }
            (Verdict::Reject(Rule::TokenTypeUnknown), Parsed::Grant(_)) => {
                Some(Self::PaddedBearerIsBearer)
            }
            (Verdict::Accept(grant), Parsed::Failed)
                if grant.expires_in.is_some_and(past_the_calendar) =>
            {
                Some(Self::LifetimePastTheCalendarIsRefused)
            }
            _ => None,
        }
    }
}

/// How many times Connect sends a token request the vendor answers with
/// `status`: three when the vendor failed (408, 429, 5xx), else once.
fn tries(status: u16) -> usize {
    if crate::domain::vendor::VendorFailure::of_status(status)
        .is_some_and(crate::domain::vendor::VendorFailure::is_transient)
    {
        3
    } else {
        1
    }
}

/// How many times a request's refresh sends the token request when the
/// vendor answers every try with `status`: once per try its patience has.
fn refresh_tries(status: u16) -> usize {
    if tries(status) == 1 {
        1
    } else {
        crate::domain::oauth::REFRESH_PATIENCE.backoff.len() + 1
    }
}

/// Whether `Deviation::UnauthorizedClientEndsTheGrant` covers this answer to
/// a refresh. A 5xx is the vendor failing, whatever its body names, so the
/// grant stands.
fn unauthorized_client_ends_the_grant(status: u16, body: &[u8]) -> bool {
    (400..500).contains(&status)
        && serde_json::from_slice::<Value>(body)
            .is_ok_and(|body| body["error"] == "unauthorized_client")
}

/// Whether `Deviation::UnreadRefusalEndsTheGrant` covers this answer to a
/// refresh by Connect's own client: a refusal (a 4xx but 401, 408 and 429)
/// whose body names no error code (a short run of lowercase letters,
/// digits, `_`, `.` and `-`).
fn unread_refusal_ends_the_grant(status: u16, body: &[u8]) -> bool {
    let names_a_code = |code: &str| {
        !code.is_empty()
            && code.len() <= 64
            && code.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"_.-".contains(&byte)
            })
    };
    (400..500).contains(&status)
        && ![401, 408, 429].contains(&status)
        && !serde_json::from_slice::<Value>(body)
            .is_ok_and(|body| body["error"].as_str().is_some_and(names_a_code))
}

/// Connect and the reference on one case.
enum Comparison {
    Agree,
    Intended(Deviation),
    Differ(String),
}

async fn compare(provider: &VendorOAuth, vendor: &Vendor, case: &ParsingCase) -> Comparison {
    let differ_unless = |agrees: bool, difference: String| {
        if agrees {
            Comparison::Agree
        } else {
            Comparison::Differ(difference)
        }
    };
    let (status, body) = (case.response.status, case.response.body.0.as_slice());
    let parsed = connect_parses(provider, vendor, case).await;
    let verdict = match case.grant {
        TokenGrant::Code => reference_token_response(status, body),
        TokenGrant::Refresh => match reference_refresh_response(status, body) {
            RefreshVerdict::InvalidGrant => {
                return differ_unless(
                    matches!(parsed, Parsed::InvalidGrant),
                    format!("the RFC: the grant is dead; Connect: {parsed:?}"),
                );
            }
            RefreshVerdict::Failed
                if matches!(parsed, Parsed::InvalidGrant)
                    && unauthorized_client_ends_the_grant(status, body) =>
            {
                return Comparison::Intended(Deviation::UnauthorizedClientEndsTheGrant);
            }
            RefreshVerdict::Failed
                if matches!(parsed, Parsed::InvalidGrant)
                    && unread_refusal_ends_the_grant(status, body) =>
            {
                return Comparison::Intended(Deviation::UnreadRefusalEndsTheGrant);
            }
            RefreshVerdict::Failed => {
                return differ_unless(
                    matches!(parsed, Parsed::Failed),
                    format!("the RFC: the refresh failed, the grant stands; Connect: {parsed:?}"),
                );
            }
            RefreshVerdict::Unspecified(_) => return Comparison::Agree,
            RefreshVerdict::Token(verdict) => verdict,
        },
    };
    if let Some(deviation) = Deviation::of(&verdict, &parsed) {
        return Comparison::Intended(deviation);
    }
    match (&verdict, &parsed) {
        (Verdict::Unspecified(_), Parsed::Grant(_) | Parsed::Failed) => Comparison::Agree,
        (Verdict::Reject(_), Parsed::Failed) => Comparison::Agree,
        (Verdict::Accept(expected), Parsed::Grant(grant)) => {
            let previous_refresh =
                (case.grant == TokenGrant::Refresh).then(|| PREVIOUS_REFRESH.to_owned());
            let refresh = expected.refresh_token.clone().or(previous_refresh);
            let scopes = expected
                .scopes
                .clone()
                .unwrap_or_else(|| vec!["requested".to_owned()]);
            let expiry_agrees = match (expected.expires_in, grant.expires_at) {
                (None, None) => true,
                (Some(seconds), Some(expiry)) => i64::try_from(seconds)
                    .ok()
                    .and_then(chrono::Duration::try_seconds)
                    .is_some_and(|lifetime| {
                        (expiry - (Utc::now() + lifetime)).abs() < chrono::Duration::seconds(60)
                    }),
                _ => false,
            };
            let comma_split: Vec<String> = scopes
                .iter()
                .flat_map(|scope| scope.split(','))
                .filter(|scope| !scope.is_empty())
                .map(str::to_owned)
                .collect();
            if grant.scopes != scopes && grant.scopes == comma_split {
                return Comparison::Intended(Deviation::CommasSeparateScopes);
            }
            let agrees = grant.access_token == expected.access_token
                && grant.refresh_token == refresh
                && grant.scopes == scopes
                && grant.token_type.eq_ignore_ascii_case("bearer")
                && expiry_agrees;
            differ_unless(
                agrees,
                format!(
                    "both accept, but the RFC reads {expected:?} and Connect reads \
                     refresh token {:?}, scopes {:?}, expiry {:?}",
                    grant.refresh_token, grant.scopes, grant.expires_at
                ),
            )
        }
        (verdict, parsed) => {
            Comparison::Differ(format!("the RFC says {verdict:?}; Connect says {parsed:?}"))
        }
    }
}

#[tokio::test]
async fn token_responses_are_read_as_rfc_6749_says_or_differ_on_purpose() {
    let trap = Trap::start().await;
    let vendor = Vendor::start(&trap).await;
    let provider = VendorOAuth::new().unwrap();
    let (accepted, rejected) = (Cell::new(0_u64), Cell::new(0_u64));
    let deviations = RefCell::new(BTreeSet::new());

    let default_run = fuzz(
        "token_responses_are_read_as_rfc_6749_says_or_differ_on_purpose",
        1_500,
        |rng| {
            let grant = if rng.random_bool(0.5) {
                TokenGrant::Code
            } else {
                TokenGrant::Refresh
            };
            let response = if grant == TokenGrant::Refresh && rng.random_bool(0.4) {
                error_response(rng)
            } else {
                token_response(rng, "mock-at-fuzzed", "mock-rt-fuzzed")
            };
            ParsingCase { grant, response }
        },
        async |case| {
            match reference_token_response(case.response.status, &case.response.body.0) {
                Verdict::Accept(_) => accepted.set(accepted.get() + 1),
                _ => rejected.set(rejected.get() + 1),
            }
            let comparison = compare(&provider, &vendor, case).await;
            let strayed = take_seen(&trap.seen);
            ensure!(
                strayed.is_empty(),
                "the token endpoint's redirect was followed: {strayed:?}"
            );
            let difference = match comparison {
                Comparison::Agree => return Ok(()),
                Comparison::Intended(deviation) => {
                    deviations.borrow_mut().insert(deviation);
                    return Ok(());
                }
                Comparison::Differ(difference) => difference,
            };
            let with_body = |body: &[u8]| {
                let mut case = case.clone();
                case.response.body = Bytes(body.to_vec());
                case
            };
            let smallest = shrink(&case.response.body.0, 400, async |body: &[u8]| {
                let comparison = compare(&provider, &vendor, &with_body(body)).await;
                matches!(comparison, Comparison::Differ(_))
            })
            .await;
            let smaller = with_body(&smallest);
            let difference = match compare(&provider, &vendor, &smaller).await {
                Comparison::Differ(difference) => difference,
                _ => difference,
            };
            Err(format!(
                "{difference}\nsmallest body that still disagrees, \
                 to a {:?} grant with status {}: {:?}",
                case.grant, case.response.status, smaller.response.body
            ))
        },
    )
    .await;
    if default_run {
        assert!(
            accepted.get() > 30 && rejected.get() > 30,
            "the generator covers both verdicts"
        );
        // A deviation nothing runs into any more is one to take off the list.
        assert_eq!(
            deviations.into_inner().into_iter().collect::<Vec<_>>(),
            Deviation::ALL
        );
    }
}

#[test]
fn the_reference_reads_rfc_6749s_own_examples() {
    // Section 5.1's example response.
    let example = json!({
        "access_token": "2YotnFZFEjr1zCsicMWpAA",
        "token_type": "example",
        "expires_in": 3600,
        "refresh_token": "tGzv3JOkF0XG5Qx2TlKWIA",
        "example_parameter": "example_value",
    })
    .to_string();
    let example = example.as_bytes();
    assert_eq!(
        reference_token_response(200, example),
        Verdict::Reject(Rule::TokenTypeUnknown)
    );
    let bearer = String::from_utf8_lossy(example).replace("\"example\"", "\"bearer\"");
    assert_eq!(
        reference_token_response(200, bearer.as_bytes()),
        Verdict::Accept(ReferenceGrant {
            access_token: "2YotnFZFEjr1zCsicMWpAA".into(),
            refresh_token: Some("tGzv3JOkF0XG5Qx2TlKWIA".into()),
            expires_in: Some(3600),
            scopes: None,
        })
    );
    // Section 5.2's example error, and the one that ends a grant.
    assert_eq!(
        reference_refresh_response(400, br#"{"error":"invalid_request"}"#),
        RefreshVerdict::Failed
    );
    assert_eq!(
        reference_refresh_response(400, br#"{"error":"invalid_grant"}"#),
        RefreshVerdict::InvalidGrant
    );
    assert_eq!(
        reference_refresh_response(503, b"upstream connect error"),
        RefreshVerdict::Failed
    );
}

// ---------------------------------------------------------------------------
// Bugs the fuzzers found
// ---------------------------------------------------------------------------

/// Connect against a vendor whose authorization server publishes `metadata`,
/// with `{vendor}` standing for the vendor's origin. Returns the answer to a
/// user opening a connect link.
async fn open_connect_link_with_metadata(metadata: Value) -> Reply {
    let vendor = MockServer::start().await;
    let metadata = metadata.to_string().replace("{vendor}", &vendor.uri());
    Mock::given(wiremock::matchers::path(
        "/.well-known/oauth-authorization-server/mcp",
    ))
    .respond_with(ResponseTemplate::new(200).set_body_raw(metadata, "application/json"))
    .mount(&vendor)
    .await;
    Mock::given(wiremock::matchers::path("/mcp"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&vendor)
        .await;
    let harness = Harness::new(format!("{}/mcp", vendor.uri()), &[CUSTOMER_ORIGIN]).await;
    let session = harness.create_session("user-a", REDIRECT_URL).await;
    harness.open_connect_link(&session).await.unwrap()
}

// Was a bug, fixed: `state` goes to Postgres as a text parameter, and Postgres refuses a
// NUL byte in text. The lookup fails as a storage error, so anyone can turn
// the public callback into a 500 with `?state=%00`. It should be the 400
// every other unknown state gets.
#[tokio::test]
async fn a_nul_byte_in_the_callback_state_is_a_bad_request() {
    let trap = Trap::start().await;
    let vendor = Vendor::start(&trap).await;
    let harness = Harness::new(vendor.mcp_url(), &[CUSTOMER_ORIGIN]).await;
    let reply = harness
        .get("/v1/oauth/callback?state=%00&code=mock-code")
        .await;
    assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{reply:?}");
    assert_eq!(reply.body, crate::expired_connect_page_html());
}

// Was a bug, fixed: the same NUL byte, in a redirect URL on an allowed origin. The URL
// parses (the parser escapes or trims the byte), the session insert fails,
// and the customer gets a 500 where `invalid_redirect_url` belongs.
#[tokio::test]
async fn a_nul_byte_in_a_redirect_url_is_a_bad_request() {
    let trap = Trap::start().await;
    let vendor = Vendor::start(&trap).await;
    let harness = Harness::new(vendor.mcp_url(), &[CUSTOMER_ORIGIN]).await;
    for redirect_url in [
        "https://customer.example/do\0ne",
        "https://customer.example/done\0",
    ] {
        let reply = harness.create_session("user-a", redirect_url).await;
        assert_eq!(reply.status, StatusCode::BAD_REQUEST, "{reply:?}");
    }
}

// Was a bug, fixed: and once more from the vendor's side. An issuer with a NUL byte in
// the authorization server's metadata passes discovery and fails the insert
// of the flow's state: a 500 for what is the vendor's broken metadata, a 502.
#[tokio::test]
async fn a_nul_byte_in_the_vendors_issuer_is_the_vendors_failure() {
    let reply = open_connect_link_with_metadata(json!({
        "issuer": "{vendor}/\0",
        "authorization_endpoint": "{vendor}/authorize",
        "token_endpoint": "{vendor}/token",
        "response_types_supported": ["code"],
        "code_challenge_methods_supported": ["S256"],
    }))
    .await;
    assert!(is_sent_back(&reply, "oauth_failed"), "{reply:?}");
}

// Was a bug, fixed: a 200 token response whose `access_token` is the empty string is
// stored as a grant, and the user is told they're connected. RFC 6749 makes
// the access token at least one character (appendix A.12); every later call
// with this grant fails at the vendor. It should be `exchange_failed`.
#[tokio::test]
async fn a_token_response_with_an_empty_access_token_is_refused() {
    let trap = Trap::start().await;
    let vendor = Vendor::start(&trap).await;
    let harness = Harness::new(vendor.mcp_url(), &[CUSTOMER_ORIGIN]).await;
    let state = harness.start("user-a").await.unwrap();
    vendor.answer_exchange(VendorResponse::json(
        200,
        &json!({"access_token": "", "token_type": "Bearer"}),
    ));
    let reply = harness.callback(&state, "mock-code").await;
    assert_eq!(
        reply.location.as_deref(),
        Some(return_url(Err("exchange_failed")).as_str())
    );
    assert_eq!(harness.stored_rows("user-a").await, (0, 0));
}

// Was a bug, fixed: Connect sends the user's browser to whatever `authorization_endpoint`
// the vendor's metadata names, and later posts the code, the PKCE verifier
// and the client secret to whatever `token_endpoint` it names: plain HTTP on
// a public host, or no web URL at all. OAuth 2.1 (section 1.5) and the MCP
// authorization spec ("Communication Security") require HTTPS for both,
// loopback aside. Neither rmcp nor Connect checks; the flow should not start.
#[tokio::test]
async fn authorization_starts_only_at_an_https_or_loopback_endpoint() {
    for (authorization_endpoint, token_endpoint) in [
        ("http://vendor.invalid/authorize", "{vendor}/token"),
        ("{vendor}/authorize", "http://vendor.invalid/token"),
        ("javascript:alert(document.domain)//", "{vendor}/token"),
        ("{vendor}/authorize", "file:///etc/passwd"),
    ] {
        let reply = open_connect_link_with_metadata(json!({
            "issuer": "{vendor}",
            "authorization_endpoint": authorization_endpoint,
            "token_endpoint": token_endpoint,
            "response_types_supported": ["code"],
            "code_challenge_methods_supported": ["S256"],
        }))
        .await;
        assert!(
            is_sent_back(&reply, "oauth_failed"),
            "{authorization_endpoint} and {token_endpoint}: {reply:?}"
        );
    }
}

// Was a bug, fixed: metadata fetched from one authorization server may name any issuer,
// and Connect takes it (RFC 8414 section 3.3 says it MUST match, or the
// metadata MUST NOT be used). The issuer is the key Connect files a DCR
// client and its secret under, so a vendor that names another vendor's
// issuer is handed that vendor's client at its own token endpoint.
#[tokio::test]
async fn metadata_naming_another_issuer_is_refused() {
    let reply = open_connect_link_with_metadata(json!({
        "issuer": "https://accounts.other.invalid",
        "authorization_endpoint": "{vendor}/authorize",
        "token_endpoint": "{vendor}/token",
        "response_types_supported": ["code"],
        "code_challenge_methods_supported": ["S256"],
    }))
    .await;
    assert!(is_sent_back(&reply, "oauth_failed"), "{reply:?}");
}

// Was a bug, fixed: Airtable's documented token response has `"token_type": "Bearer "`,
// with a trailing space (crates/connect_vendor_mock/observations/airtable/docs.json).
// Connect compares the type to "Bearer" exactly, bar case, so the exchange
// fails. The RFC reference refuses it too, which is why the differential is
// silent: this is a vendor quirk Connect has to tolerate, not a rule.
#[tokio::test]
async fn airtables_token_type_with_a_trailing_space_is_accepted() {
    let trap = Trap::start().await;
    let vendor = Vendor::start(&trap).await;
    let harness = Harness::new(vendor.mcp_url(), &[CUSTOMER_ORIGIN]).await;
    let state = harness.start("user-a").await.unwrap();
    vendor.answer_exchange(VendorResponse::json(
        200,
        &json!({
            "access_token": "mock-at-airtable",
            "token_type": "Bearer ",
            "expires_in": 3600,
            "refresh_token": "mock-rt-airtable",
            "refresh_expires_in": 5_184_000,
            "scope": "data.records:read",
        }),
    ));
    let reply = harness.callback(&state, "mock-code").await;
    assert_eq!(reply.location.as_deref(), Some(return_url(Ok(())).as_str()));
}

// Was a bug, fixed: the callback ignores `iss`. When a vendor's metadata says it sends
// the parameter (`authorization_response_iss_parameter_supported`), RFC 9207
// has the client refuse a callback whose `iss` is missing or isn't that
// vendor's issuer: every vendor shares Connect's one callback URL, the
// setting mix-up attacks need. Connect exchanges the code regardless.
#[tokio::test]
async fn a_callback_from_another_issuer_is_refused() {
    let vendor = MockServer::start().await;
    Mock::given(wiremock::matchers::path(
        "/.well-known/oauth-authorization-server/mcp",
    ))
    .respond_with(ResponseTemplate::new(200).set_body_json(json!({
        "issuer": vendor.uri(),
        "authorization_endpoint": format!("{}/authorize", vendor.uri()),
        "token_endpoint": format!("{}/token", vendor.uri()),
        "response_types_supported": ["code"],
        "code_challenge_methods_supported": ["S256"],
        "authorization_response_iss_parameter_supported": true,
    })))
    .mount(&vendor)
    .await;
    Mock::given(wiremock::matchers::path("/token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "mock-at-mixed-up", "token_type": "Bearer",
        })))
        .mount(&vendor)
        .await;
    Mock::given(wiremock::matchers::path("/mcp"))
        .respond_with(ResponseTemplate::new(401))
        .mount(&vendor)
        .await;
    let harness = Harness::new(format!("{}/mcp", vendor.uri()), &[CUSTOMER_ORIGIN]).await;
    let state = harness.start("user-a").await.unwrap();
    let reply = harness
        .get(&format!(
            "/v1/oauth/callback?state={state}&code=mock-code&iss=https%3A%2F%2Fevil.invalid"
        ))
        .await;
    assert_ne!(reply.location.as_deref(), Some(return_url(Ok(())).as_str()));
    assert_eq!(harness.stored_rows("user-a").await, (0, 0));
}
