//! Driving connect flows: whole flows through [`Browser`](crate::Browser), or
//! screen by screen, for tests that need to hold a callback, replay it or
//! type into a form.
//!
//! The helpers act as Macro's web app too: a successful flow lands on
//! Macro's callback with `session` and a one-time `confirm` code, and the
//! web app, signed in as the user who began the flow, passes the code to
//! `Connect::confirm` ([`World::land`]). Each code read is registered as a
//! canary, and noted text hides it, so the canary scans prove it went
//! nowhere but that landing.

use std::collections::BTreeMap;

use connector_core::model::{
    ConnectOptions, ConnectSession, ConnectTarget, Connection, Error, Input, MacroUserId, Result,
    Screen, Secret, SessionId, SessionOutcome, Step,
};
use connector_core::ports::inbound::{Connect, HostedFlow};
use url::Url;

use super::World;
use crate::browser::{BrowserError, redacted};
use crate::modes::Mode;
use crate::vendor::{Consent, Refusal};

/// One connect flow run to its end through a [`Browser`](crate::Browser).
#[derive(Debug)]
pub struct ConnectRun {
    /// What `begin` returned.
    pub session: ConnectSession,
    /// Where the service finally sent the browser, or why it never got there.
    pub landing: std::result::Result<Url, BrowserError>,
    /// What `Connect::confirm` answered, as Macro's web app called it with
    /// the landing's code; `None` if the landing carried none.
    pub confirmed: Option<Result<Connection>>,
    /// What `Connect::session` says about the flow afterwards.
    pub outcome: Result<SessionOutcome>,
    /// Everything the browser was shown.
    pub transcript: Vec<String>,
}

impl ConnectRun {
    /// The connection, or a panic saying how the flow went instead.
    pub fn connected(&self) -> Connection {
        match &self.outcome {
            Ok(SessionOutcome::Connected(c)) => c.clone(),
            other => panic!(
                "expected the flow to connect, got outcome {other:?}, landing {:?}, transcript {:#?}",
                self.landing, self.transcript
            ),
        }
    }
}

/// A connect flow started and taken to the vendor's page, screen by screen.
#[derive(Debug, Clone)]
pub struct AtVendor {
    /// What `begin` returned.
    pub session: ConnectSession,
    /// The vendor page the service redirected to (authorize or install URL).
    pub url: Url,
}

impl World {
    /// `Connect::begin` for `mode`'s target with [`Env::options`](super::Env::options); the
    /// result is noted for canary scans.
    pub async fn begin(&self, user: &MacroUserId, mode: &Mode) -> Result<ConnectSession> {
        self.begin_with(user, mode.target.clone(), self.options())
            .await
    }

    /// `Connect::begin` with any target and options; noted for canary scans.
    pub async fn begin_with(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> Result<ConnectSession> {
        let res = self.service.begin(user, target, opts).await;
        self.note("begin", &res);
        res
    }

    /// `Connect::confirm` as `user`, with `code`; the result is noted for
    /// canary scans (the code is not).
    pub async fn confirm(
        &self,
        user: &MacroUserId,
        id: &SessionId,
        code: &str,
    ) -> Result<Connection> {
        let res = self.service.confirm(user, id, code).await;
        self.note("confirm", &res);
        res
    }

    /// What Macro's web app does when the browser lands on its callback at
    /// `landing` for session `id`: reads the `confirm` code (registered as
    /// a canary from then on) and confirms it as `user`. `None` if the
    /// landing carries no code (a failed flow).
    pub async fn land(
        &self,
        user: &MacroUserId,
        id: &SessionId,
        landing: &Url,
    ) -> Option<Result<Connection>> {
        let code = self.confirm_code(landing)?;
        Some(self.confirm(user, id, &code).await)
    }

    /// [`World::land`] for a screen: a `Done` screen's redirect, if any.
    pub async fn land_screen(
        &self,
        user: &MacroUserId,
        id: &SessionId,
        screen: &Result<Screen>,
    ) -> Option<Result<Connection>> {
        match screen {
            Ok(Screen::Done { redirect }) => self.land(user, id, redirect).await,
            _ => None,
        }
    }

    /// The `confirm` code `landing` carries, registered as a canary: from
    /// now on it may appear nowhere the scans look.
    pub fn confirm_code(&self, landing: &Url) -> Option<String> {
        let code = query(landing).remove(CONFIRM_PARAM)?;
        self.canaries.register(&code);
        Some(code)
    }

    /// `Connect::session`; noted for canary scans.
    pub async fn outcome(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        let res = self.service.session(user, id).await;
        self.note("session outcome", &res);
        res
    }

    /// Begins a flow for `mode` and runs it in a fresh browser as the user
    /// of `mode`'s vendor choosing `consent`, then reads the outcome. Panics
    /// if `begin` fails.
    pub async fn connect(&self, user: &MacroUserId, mode: &Mode, consent: &Consent) -> ConnectRun {
        let session = self
            .begin(user, mode)
            .await
            .unwrap_or_else(|e| panic!("begin for mode {} failed: {e:?}", mode.name));
        self.run_session(user, mode, &session, consent).await
    }

    /// Runs an already begun flow in a fresh browser, then reads the outcome.
    pub async fn run_session(
        &self,
        user: &MacroUserId,
        mode: &Mode,
        session: &ConnectSession,
        consent: &Consent,
    ) -> ConnectRun {
        let mut browser = self.browser();
        let landing = browser.connect(session, &mode.profile.name, consent).await;
        let transcript = browser.transcript().to_vec();
        self.note("browser landing", &landing);
        self.note_transcript(&transcript);
        let confirmed = match &landing {
            Ok(url) => self.land(user, &session.id, url).await,
            Err(_) => None,
        };
        let outcome = self.outcome(user, &session.id).await;
        ConnectRun {
            session: session.clone(),
            landing,
            confirmed,
            outcome,
            transcript,
        }
    }

    /// Connects vendor account `account` of `mode` for `user`, approving
    /// everything, and returns the connection; panics unless it connected.
    pub async fn connect_ok(&self, user: &MacroUserId, mode: &Mode, account: &str) -> Connection {
        let run = self
            .connect(
                user,
                mode,
                &Consent::Approve {
                    account: account.to_owned(),
                },
            )
            .await;
        let connection = run.connected();
        self.note("connection", &connection);
        connection
    }

    /// `HostedFlow::page` with `Input::Start`: the browser opens the hosted
    /// page. Noted for canary scans.
    pub async fn open(&self, session: &SessionId) -> Result<Screen> {
        let res = self.service.page(session, Input::Start).await;
        self.note("screen", &res);
        res
    }

    /// `HostedFlow::page` with a submitted form, then, if the flow is done,
    /// confirmed by the user who began it ([`World::land_as_owner`]). Noted
    /// for canary scans.
    pub async fn submit(&self, session: &SessionId, values: &[(&str, &str)]) -> Result<Screen> {
        let res = self.submit_unconfirmed(session, values).await;
        self.land_as_owner(&res).await;
        res
    }

    /// `HostedFlow::page` with a submitted form, and nothing more: a `Done`
    /// screen's code is left unconfirmed. Noted for canary scans.
    pub async fn submit_unconfirmed(
        &self,
        session: &SessionId,
        values: &[(&str, &str)],
    ) -> Result<Screen> {
        let form = values
            .iter()
            .map(|(k, v)| ((*k).to_owned(), Secret((*v).to_owned())))
            .collect();
        let res = self.service.page(session, Input::Form(form)).await;
        self.note("screen", &res);
        res
    }

    /// `HostedFlow::callback`: the browser arrives at the service's callback
    /// with `query`, then, if the flow is done, Macro's web app confirms it
    /// as the user who began it ([`World::land_as_owner`]). Noted for canary
    /// scans.
    pub async fn arrive(&self, query: BTreeMap<String, String>) -> Result<Screen> {
        let res = self.arrive_unconfirmed(query).await;
        self.land_as_owner(&res).await;
        res
    }

    /// `HostedFlow::callback`, and nothing more: a `Done` screen's code is
    /// left unconfirmed, for tests of who may confirm it. Noted for canary
    /// scans.
    pub async fn arrive_unconfirmed(&self, query: BTreeMap<String, String>) -> Result<Screen> {
        let res = self.service.callback(query).await;
        self.note("screen", &res);
        res
    }

    /// A `Done` screen whose redirect carries a confirm code, confirmed the
    /// way an honest browser's Macro tab does: as the user who began the
    /// session the redirect names (read from the session store). `None` for
    /// any other screen.
    pub async fn land_as_owner(&self, screen: &Result<Screen>) -> Option<Result<Connection>> {
        let Ok(Screen::Done { redirect }) = screen else {
            return None;
        };
        let id = SessionId(query(redirect).remove(SESSION_PARAM)?);
        let owner = self
            .sessions
            .sessions()
            .into_iter()
            .find(|s| s.id == id)
            .map(|s| s.user)?;
        self.land(&owner, &id, redirect).await
    }

    /// Begins a flow for `mode` and opens the hosted page; a form asked
    /// first (a shop) is filled with what vendor account `account` would type.
    /// Panics unless the service then redirects to the vendor.
    pub async fn to_vendor(&self, user: &MacroUserId, mode: &Mode, account: &str) -> AtVendor {
        let session = self
            .begin(user, mode)
            .await
            .unwrap_or_else(|e| panic!("begin for mode {} failed: {e:?}", mode.name));
        let mut screen = self.open(&session.id).await;
        if let Ok(Screen::Step(Step::Form(fields))) = &screen {
            let typed: Vec<(String, String)> = fields
                .iter()
                .map(|f| {
                    let value = self
                        .vendor
                        .typed(&mode.profile.name, account, &f.name)
                        .unwrap_or_else(|| {
                            panic!(
                                "vendor {} has no {} for {account}",
                                mode.profile.name, f.name
                            )
                        });
                    (f.name.clone(), value)
                })
                .collect();
            let values: Vec<(&str, &str)> = typed
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            screen = self.submit(&session.id, &values).await;
        }
        match screen {
            Ok(Screen::Step(Step::Redirect(url))) => AtVendor { session, url },
            other => panic!(
                "mode {}: expected a redirect to the vendor, got {other:?}",
                mode.name
            ),
        }
    }

    /// The vendor's page at `at.url` with `consent`: where the vendor sends
    /// the browser back to (the callback the flow's vendor holds, see
    /// [`Env::callbacks`](super::Env::callbacks)), as query parameters.
    /// The transcript notes the redirect with its `code` hidden, as
    /// [`Browser`](crate::Browser) does: the code is the vendor's, so a code
    /// anywhere in a transcript was put there by the service.
    pub fn consent_at_vendor(
        &self,
        at: &AtVendor,
        consent: &Consent,
    ) -> std::result::Result<BTreeMap<String, String>, Refusal> {
        let back = self.vendor.browse(&at.url, consent)?;
        self.note_transcript(&[format!("vendor redirect {}", redacted(&back))]);
        // The callback the flow's vendor holds; the public origin's for a
        // flow this world didn't begin (unit tests of the helpers).
        let target = self
            .sessions
            .sessions()
            .into_iter()
            .find(|s| s.id == at.session.id)
            .map(|s| s.target);
        let held = self
            .modes
            .iter()
            .find(|m| target.as_ref() == Some(&m.target))
            .map(|m| &self.callbacks[m.name])
            .unwrap_or(&self.callback);
        assert_eq!(
            without_query(&back),
            held.as_str(),
            "the vendor sent the browser somewhere other than the callback it holds for this flow"
        );
        Ok(query(&back))
    }

    /// The whole flow screen by screen: to the vendor, approve as `account`,
    /// back to the callback, then confirmed as `user` the way Macro's web app
    /// does ([`World::land_screen`]). Returns the callback query too, for
    /// replays.
    pub async fn connect_by_hand(
        &self,
        user: &MacroUserId,
        mode: &Mode,
        account: &str,
    ) -> (AtVendor, BTreeMap<String, String>, Result<Screen>) {
        let at = self.to_vendor(user, mode, account).await;
        let back = self
            .consent_at_vendor(
                &at,
                &Consent::Approve {
                    account: account.to_owned(),
                },
            )
            .unwrap_or_else(|r| panic!("mode {}: the vendor refused: {r:?}", mode.name));
        let screen = self.arrive_unconfirmed(back.clone()).await;
        self.land_screen(user, &at.session.id, &screen).await;
        (at, back, screen)
    }

    /// A flow taken to the vendor's page (a form asked first filled as
    /// `alice`), where the user presses "Deny"; back to the callback.
    pub async fn decline_by_hand(
        &self,
        user: &MacroUserId,
        mode: &Mode,
    ) -> (AtVendor, Result<Screen>) {
        let at = self.to_vendor(user, mode, "alice").await;
        let back = self
            .consent_at_vendor(&at, &Consent::Decline)
            .unwrap_or_else(|r| panic!("mode {}: the vendor refused: {r:?}", mode.name));
        let screen = self.arrive(back).await;
        (at, screen)
    }
}

/// A URL's query parameters, decoded. A repeated name keeps its last value.
pub fn query(url: &Url) -> BTreeMap<String, String> {
    url.query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect()
}

/// A URL without its query and fragment.
pub fn without_query(url: &Url) -> String {
    let mut url = url.clone();
    url.set_query(None);
    url.set_fragment(None);
    url.to_string()
}

/// Panics unless `landing` is Macro's callback (`callback_url`) carrying
/// `session`'s ID and, after a flow that succeeded, its one-time `confirm`
/// code: no other parameter, no fragment.
pub fn assert_lands_with_only_the_session(landing: &Url, callback_url: &Url, session: &SessionId) {
    assert_eq!(
        without_query(landing),
        without_query(callback_url),
        "the flow must end on Macro's callback"
    );
    assert_eq!(landing.fragment(), None, "nothing rides in a fragment");
    let pairs: Vec<(String, String)> = landing
        .query_pairs()
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    let names: Vec<&str> = pairs.iter().map(|(k, _)| k.as_str()).collect();
    assert!(
        names == [SESSION_PARAM] || names == [SESSION_PARAM, CONFIRM_PARAM],
        "Macro's callback carries only the session ID and a confirm code, got {landing}"
    );
    assert_eq!(
        pairs[0].1, session.0,
        "Macro's callback carries the session ID, got {landing}"
    );
    if let Some((_, code)) = pairs.get(1) {
        assert!(!code.is_empty(), "an empty confirm code in {landing}");
        assert_ne!(code, &session.0, "the confirm code is not the session ID");
    }
}

/// The query parameter Macro's callback carries the session ID in.
pub const SESSION_PARAM: &str = "session";
/// The query parameter Macro's callback carries the one-time confirm code in.
pub const CONFIRM_PARAM: &str = "confirm";

/// Whether `res` is the refusal a dead (expired, finished or unknown)
/// session gets: `NotFound`, or `Invalid` with a reason for the user.
pub fn is_refused<T>(res: &Result<T>) -> bool {
    matches!(res, Err(Error::NotFound | Error::Invalid(_)))
}
