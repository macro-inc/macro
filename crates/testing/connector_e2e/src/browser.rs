//! A browser on the public router: opens the hosted page over HTTP, fills
//! the HTML forms it renders, follows 303s and meta-refresh pages, lets the
//! testkit's [`FakeVendor`](connector_testkit::FakeVendor) play the vendor's
//! consent page, and comes back to the OAuth callback, until the service
//! sends it to Macro's web app.

use std::collections::BTreeMap;

use connector_core::conventions::CONFIRM_PARAM;
use connector_core::model::{ConnectSession, Connection, MacroUserId, SessionId, SessionOutcome};
use connector_testkit::modes::Mode;
use connector_testkit::vendor::{Consent, Refusal};
use connector_testkit::world::{CALLBACK_PATH, WEB_ORIGIN};
use http::{Method, StatusCode, header};
use url::Url;

use crate::api::{ApiError, Reply};
use crate::stack::{Stack, parse};

/// More pages than this and the flow is looping.
const MAX_STEPS: usize = 16;

/// Why a flow never reached Macro's web app.
#[derive(Clone, Debug)]
pub enum BrowserError {
    /// A page answered something a browser can't go on from.
    Service {
        /// The status.
        status: StatusCode,
        /// The body.
        body: String,
    },
    /// The vendor's page refused to send the browser back.
    Vendor(Refusal),
    /// A redirect went somewhere neither the vendor nor the service serves.
    Unexpected(Url),
    /// More pages than any real flow has.
    TooManySteps,
}

/// One connect flow run to its end over HTTP.
#[derive(Debug)]
pub struct ConnectRun {
    /// What `POST /connect…` returned.
    pub session: ConnectSession,
    /// Where the service finally sent the browser, or why it never got there.
    pub landing: Result<Url, BrowserError>,
    /// What `POST /sessions/{id}/confirm` answered, as Macro's web app
    /// called it with the landing's one-time code; `None` when the landing
    /// carries none (a failed flow).
    pub confirmed: Option<Result<Connection, ApiError>>,
    /// What `GET /sessions/{id}` says afterwards.
    pub outcome: Result<SessionOutcome, ApiError>,
    /// Every page the browser was shown.
    pub transcript: Vec<String>,
}

impl ConnectRun {
    /// The connection, or a panic saying how the flow went instead.
    pub fn connected(&self) -> Connection {
        match &self.outcome {
            Ok(SessionOutcome::Connected(c)) => c.clone(),
            other => panic!(
                "expected the flow to connect, got outcome {other:?}, confirmed {:?}, landing {:?}, transcript {:#?}",
                self.confirmed, self.landing, self.transcript
            ),
        }
    }
}

/// What the browser does next.
enum Nav {
    Get(Url),
    Post(Url, Vec<(String, String)>),
}

/// A browser on one stack. Every page it is shown is noted on the stack.
pub struct HttpBrowser<'a> {
    stack: &'a Stack,
    transcript: Vec<String>,
}

impl<'a> HttpBrowser<'a> {
    /// A fresh browser.
    pub fn new(stack: &'a Stack) -> Self {
        HttpBrowser {
            stack,
            transcript: Vec::new(),
        }
    }

    /// Every page and redirect, as text.
    pub fn transcript(&self) -> &[String] {
        &self.transcript
    }

    fn note(&mut self, line: String) {
        self.stack.note("browser", &line);
        self.transcript.push(line);
    }

    /// Runs the flow at `session.url` as the user of vendor `app` choosing
    /// `consent`; returns where the service finally sends the browser.
    pub async fn connect(
        &mut self,
        session: &ConnectSession,
        app: &str,
        consent: &Consent,
    ) -> Result<Url, BrowserError> {
        let mut page = self.stack.config.public_origin.clone();
        page.set_path(&format!("/connect/{}", session.id.0));
        if session.url != page {
            return Err(BrowserError::Unexpected(session.url.clone()));
        }
        let mut nav = Nav::Get(session.url.clone());
        for _ in 0..MAX_STEPS {
            let (url, reply) = match nav {
                Nav::Get(url) => {
                    self.note(format!("GET {}", hidden(&url)));
                    let reply = self.stack.public(get(&url)).await;
                    (url, reply)
                }
                Nav::Post(url, values) => {
                    let names: Vec<&str> = values.iter().map(|(k, _)| k.as_str()).collect();
                    self.note(format!("POST {} [{}]", url, names.join(", ")));
                    let reply = self.stack.public(post_form(&url, &values)).await;
                    (url, reply)
                }
            };
            self.note(format!("{} {}", reply.status, reply.text()));
            let next = match next_url(&reply) {
                Some(next) => next,
                None => {
                    let fields = form_fields(&reply);
                    if reply.status != StatusCode::OK || fields.is_empty() {
                        return Err(BrowserError::Service {
                            status: reply.status,
                            body: reply.text(),
                        });
                    }
                    let values = fields
                        .iter()
                        .map(|f| (f.clone(), self.value(app, consent, f)))
                        .collect();
                    nav = Nav::Post(url, values);
                    continue;
                }
            };
            if next.origin() == parse(WEB_ORIGIN).origin() {
                self.note(format!("done: {}", hidden(&next)));
                return Ok(next);
            }
            nav = Nav::Get(if self.is_service(&next) {
                next
            } else {
                match self.stack.vendor.browse(&next, consent) {
                    Ok(back) => {
                        self.note(format!("vendor sent the browser to {}", hidden(&back)));
                        if !self.is_service(&back) || back.path() != CALLBACK_PATH {
                            return Err(BrowserError::Unexpected(back));
                        }
                        back
                    }
                    Err(r) => {
                        self.note(format!("vendor refused: {r:?}"));
                        return Err(BrowserError::Vendor(r));
                    }
                }
            });
        }
        Err(BrowserError::TooManySteps)
    }

    /// Whether `url` is on one of the service's public origins.
    fn is_service(&self, url: &Url) -> bool {
        let config = &self.stack.config;
        url.origin() == config.public_origin.origin()
            || config
                .alias_origins
                .iter()
                .any(|a| a.origin.origin() == url.origin())
    }

    /// What the account types into `field`.
    fn value(&self, app: &str, consent: &Consent, field: &str) -> String {
        if let Consent::Typed { values, .. } = consent
            && let Some(v) = values.get(field)
        {
            return v.clone();
        }
        consent
            .account()
            .and_then(|account| self.stack.vendor.typed(app, account, field))
            .unwrap_or_default()
    }
}

impl Stack {
    /// Begins a flow for `mode` over the private API and runs it in a fresh
    /// browser as the vendor's user choosing `consent`, then reads the
    /// outcome. Panics if `begin` fails.
    pub async fn connect(&self, user: &MacroUserId, mode: &Mode, consent: &Consent) -> ConnectRun {
        let session = self
            .begin(user, mode)
            .await
            .unwrap_or_else(|e| panic!("begin for mode {} failed: {e:?}", mode.name));
        self.run_session(user, mode, &session, consent).await
    }

    /// Runs a begun flow in a fresh browser, then reads the outcome.
    pub async fn run_session(
        &self,
        user: &MacroUserId,
        mode: &Mode,
        session: &ConnectSession,
        consent: &Consent,
    ) -> ConnectRun {
        let mut browser = HttpBrowser::new(self);
        let landing = browser.connect(session, &mode.profile.name, consent).await;
        let confirmed = match &landing {
            Ok(landing) => self.land(user, &session.id, landing).await,
            Err(_) => None,
        };
        let outcome = self.outcome(user, &session.id).await;
        ConnectRun {
            session: session.clone(),
            landing,
            confirmed,
            outcome,
            transcript: browser.transcript().to_vec(),
        }
    }

    /// What Macro's web app does when the browser lands on its callback at
    /// `landing` for session `id`: reads the one-time `confirm` code
    /// (registered as a canary from then on) and confirms it as `user`.
    /// `None` if the landing carries no code (a failed flow).
    pub async fn land(
        &self,
        user: &MacroUserId,
        id: &SessionId,
        landing: &Url,
    ) -> Option<Result<Connection, ApiError>> {
        let code = landing
            .query_pairs()
            .find(|(k, _)| k == CONFIRM_PARAM)
            .map(|(_, v)| v.into_owned())?;
        self.canaries.register(&code);
        Some(self.confirm(user, id, &code).await)
    }

    /// Connects vendor account `account` of `mode`, approving everything;
    /// panics unless it connected.
    pub async fn connect_ok(&self, user: &MacroUserId, mode: &Mode, account: &str) -> Connection {
        self.connect(user, mode, &Consent::approve(account))
            .await
            .connected()
    }
}

/// A GET for `url` on the public router: its path and query, its host.
pub fn get(url: &Url) -> http::Request<axum::body::Body> {
    http::Request::builder()
        .method(Method::GET)
        .uri(path_and_query(url))
        .header(header::HOST, host(url))
        .body(axum::body::Body::empty())
        .expect("a request the suite built")
}

/// A urlencoded form post to `url` on the public router.
fn post_form(url: &Url, values: &[(String, String)]) -> http::Request<axum::body::Body> {
    let body: String = url::form_urlencoded::Serializer::new(String::new())
        .extend_pairs(values)
        .finish();
    http::Request::builder()
        .method(Method::POST)
        .uri(path_and_query(url))
        .header(header::HOST, host(url))
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(axum::body::Body::from(body))
        .expect("a request the suite built")
}

fn path_and_query(url: &Url) -> String {
    match url.query() {
        Some(q) => format!("{}?{q}", url.path()),
        None => url.path().to_owned(),
    }
}

fn host(url: &Url) -> String {
    match url.port() {
        Some(port) => format!("{}:{port}", url.host_str().unwrap_or_default()),
        None => url.host_str().unwrap_or_default().to_owned(),
    }
}

/// Where a page sends the browser: a 303's `Location`, or a meta refresh.
pub fn next_url(reply: &Reply) -> Option<Url> {
    if reply.status == StatusCode::SEE_OTHER {
        return reply.header("location").map(parse);
    }
    if reply.status != StatusCode::OK {
        return None;
    }
    let text = reply.text();
    let (_, url) = lazy_regex::regex_captures!(
        r#"<meta http-equiv="refresh" content="0;url=([^"]*)">"#,
        &text
    )?;
    Some(parse(&unescape(url)))
}

/// The `name`s of a rendered form's inputs, in order.
pub fn form_fields(reply: &Reply) -> Vec<String> {
    let text = reply.text();
    if !text.contains("<form") {
        return Vec::new();
    }
    lazy_regex::regex!(r#"<input [^>]*name="([^"]*)""#)
        .captures_iter(&text)
        .filter_map(|c| c.get(1).map(|m| unescape(m.as_str())))
        .collect()
}

/// Undoes askama's HTML escaping: named entities and numeric ones
/// (`&#38;`, `&#x2f;`).
pub(crate) fn unescape(text: &str) -> String {
    let named = BTreeMap::from([
        ("lt", "<"),
        ("gt", ">"),
        ("quot", "\""),
        ("apos", "'"),
        ("amp", "&"),
    ]);
    lazy_regex::regex!(r"&(#[0-9]+|#[xX][0-9a-fA-F]+|[a-z]+);")
        .replace_all(text, |c: &lazy_regex::Captures<'_>| {
            let entity = &c[1];
            let code = if let Some(hex) = entity
                .strip_prefix("#x")
                .or_else(|| entity.strip_prefix("#X"))
            {
                u32::from_str_radix(hex, 16).ok()
            } else if let Some(dec) = entity.strip_prefix('#') {
                dec.parse().ok()
            } else {
                return named
                    .get(entity)
                    .map_or_else(|| c[0].to_owned(), |s| (*s).to_owned());
            };
            code.and_then(char::from_u32)
                .map_or_else(|| c[0].to_owned(), String::from)
        })
        .into_owned()
}

/// `url` with a `code` value hidden (the vendor's, so a code found in a
/// scan was put there by the service, not by this browser's notes) and a
/// `confirm` code hidden (a canary once read: see [`Stack::land`]).
fn hidden(url: &Url) -> Url {
    let mut out = url.clone();
    if url
        .query_pairs()
        .any(|(k, _)| k == "code" || k == CONFIRM_PARAM)
    {
        let pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(k, v)| {
                let v = if k == "code" || k == CONFIRM_PARAM {
                    format!("<{k}>")
                } else {
                    v.into_owned()
                };
                (k.into_owned(), v)
            })
            .collect();
        out.query_pairs_mut().clear().extend_pairs(pairs);
    }
    out
}

#[cfg(test)]
mod test;
