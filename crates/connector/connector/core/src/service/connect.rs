//! `Connect` and `HostedFlow`: the connect pipeline, the same for every
//! provider.
//!
//! `begin` checks the caller's options and stores a session. Each screen of
//! the hosted page is one `ConnectMethod::advance`; what it shows is kept in
//! the session. When the method is done, the core always does the same
//! things: identify the account with the new credential, park the grant in
//! the session with the SHA-256 of a one-time confirm code, and send the
//! browser back to Macro's callback with the session ID and that code. The
//! session stays pending and nothing is stored: a flow is bound to the Macro
//! user who started it (RFC 9700 §4.7), so only `confirm`, called by Macro's
//! web app signed in as that user with the code, seals and stores the
//! connection (a reconnect of the same account keeps its `ConnectionId`),
//! finishes the session once and tells Macro. A forwarded connect link
//! therefore can't put the victim's grant under the sender's account: the
//! code lands in the victim's browser, where Macro is signed in as the
//! victim, and `confirm` refuses any other user. A failed flow finishes
//! `Failed` at once and goes back with only the session ID.
//!
//! The code goes only into that redirect: never a span, a log or the
//! session (only its digest). A wrong code is `Invalid` and may be retried
//! until the session expires; the right one spends the parked grant before
//! storing it, with `SessionRepo::swap_state` from the state it read, so it
//! works once even when two confirms race: one swap wins and stores, the
//! other is `Invalid`. Spans and logs name sessions by
//! `session_tag`, never by ID.
//!
//! The session's `FlowState` is the core's envelope ([`Kept`]) around the
//! method's own state: it also keeps the OAuth `state` the last redirect
//! carried, so a callback whose `state` doesn't match is refused before the
//! method sees it (and the session stays as it was), and the last form, so a
//! typed credential identify refuses is asked for again with a reason.
//!
//! A callback consumes the expected `state` (saved cleared) before the method
//! runs, so a replay is refused before any exchange; `set_state` has no
//! compare-and-swap, so two truly simultaneous callbacks can still both
//! exchange, and the vendor's one-time code refuses the second. `complete`
//! and `fail` treat a `finish` another request won as done: a stored
//! connection is still reported, and the browser still goes back to Macro.

use std::collections::BTreeMap;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use tracing::Instrument;
use url::Url;

use super::{
    CALLBACK_PATH, ConnectorService, HOSTED_PAGE_PATH, INSTALLED_PATH, SESSION_PARAM, origin_text,
};
use crate::conventions::{CONFIRM_PARAM, session_of_state, session_tag, with_issuing_client};
use crate::model::{
    ConnectOptions, ConnectSession, ConnectTarget, Connection, ConnectionConfig, Credential, Error,
    Event, Field, FlowState, Grant, Input, MacroUserId, Provider, ProviderId, Result, Screen,
    SessionId, SessionOutcome, Status, Step, StoredConnection, StoredSession,
};
use parked::{CONFIRM_ENTROPY_BYTES, Parked};

mod parked;
use crate::ports::inbound::{Connect, HostedFlow};
use crate::ports::outbound::Transport;
use crate::provider::{Advance, ConnectContext, ProviderSpec, Upstream};

/// The OAuth `state` query parameter.
const STATE_PARAM: &str = "state";
/// The authorization `code` query parameter.
const CODE_PARAM: &str = "code";
/// The note a typed credential gets when identify refuses it. Fixed text:
/// a provider's or method's message could quote what was typed.
const REFUSED_NOTE: &str = "That didn't work. Check what you typed and try again.";
/// Why a session waiting for its confirm code takes no more screens.
const PARKED_NOTE: &str = "this sign-in is finished; go back to Macro";

/// What the core keeps in a session between screens.
#[derive(Default, Serialize, Deserialize)]
struct Kept {
    /// The connect method's own state, base64.
    #[serde(default)]
    method: String,
    /// The `state` the last redirect carried; a callback must echo it.
    #[serde(default)]
    expect_state: Option<String>,
    /// The fields of the last form shown.
    #[serde(default)]
    form: Option<Vec<Field>>,
    /// The finished flow's grant, waiting for `confirm`.
    #[serde(default)]
    parked: Option<Parked>,
    /// `confirm` took the parked grant: the code was used.
    #[serde(default)]
    spent: bool,
}

impl Kept {
    fn load(state: &FlowState) -> Result<Kept> {
        if state.0.is_empty() {
            return Ok(Kept::default());
        }
        serde_json::from_slice(&state.0).map_err(|_| Error::Invalid("start again".into()))
    }

    fn method_state(&self) -> Result<FlowState> {
        URL_SAFE_NO_PAD
            .decode(&self.method)
            .map(FlowState)
            .map_err(|_| Error::Invalid("start again".into()))
    }

    fn after(step: &Step, method: &FlowState) -> Kept {
        let (expect_state, form) = match step {
            Step::Redirect(url) => (
                url.query_pairs()
                    .find(|(k, _)| k == STATE_PARAM)
                    .map(|(_, v)| v.into_owned()),
                None,
            ),
            Step::Form(fields) => (None, Some(fields.clone())),
        };
        Kept {
            method: URL_SAFE_NO_PAD.encode(&method.0),
            expect_state,
            form,
            ..Kept::default()
        }
    }

    /// The method is done: it takes no more screens.
    fn finished(&self) -> bool {
        self.parked.is_some() || self.spent
    }

    fn save(&self) -> Result<FlowState> {
        serde_json::to_vec(self)
            .map(FlowState)
            .map_err(|_| Error::Unavailable)
    }
}

#[async_trait]
impl Connect for ConnectorService {
    async fn providers(&self) -> Result<Vec<Provider>> {
        self.catalog.list().await
    }

    async fn begin(
        &self,
        user: &MacroUserId,
        target: ConnectTarget,
        opts: ConnectOptions,
    ) -> Result<ConnectSession> {
        let span = tracing::info_span!(
            "connector.connect",
            provider = tracing::field::Empty,
            session = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        let res = async {
            let back = &opts.callback_url;
            if !self
                .config
                .callback_origins
                .iter()
                .any(|o| o.origin() == back.origin())
            {
                return Err(Error::Invalid(
                    "the callback URL is not on a registered origin".into(),
                ));
            }
            if opts
                .scopes
                .iter()
                .any(|s| s.0.is_empty() || s.0.contains(char::is_whitespace))
            {
                return Err(Error::Invalid(
                    "a scope may not be empty or contain spaces".into(),
                ));
            }
            let (provider, spec) = self.catalog.for_target(&target).await?;
            let span = tracing::Span::current();
            span.record("provider", provider.0.as_str());
            let scopes = if opts.scopes.is_empty() {
                spec.info.scopes.iter().map(|s| s.scope.clone()).collect()
            } else {
                opts.scopes.clone()
            };

            let id = self.ports.ids.session_id();
            span.record("session", session_tag(&id).as_str());
            let expires_at = self
                .ports
                .clock
                .now()
                .saturating_add(self.config.session_ttl_secs);
            let mut url = self
                .config
                .hosted_origin
                .as_ref()
                .unwrap_or(&self.config.public_origin)
                .clone();
            url.set_path(&format!("{HOSTED_PAGE_PATH}/{}", id.0));
            url.set_query(None);
            url.set_fragment(None);
            self.ports
                .sessions
                .create(StoredSession {
                    id: id.clone(),
                    user: user.clone(),
                    target,
                    scopes,
                    callback_url: opts.callback_url,
                    state: FlowState::default(),
                    expires_at,
                    outcome: SessionOutcome::Pending,
                })
                .await?;
            Ok(ConnectSession {
                id,
                url,
                expires_at,
            })
        }
        .instrument(span.clone())
        .await;
        let outcome = match &res {
            Ok(_) => "started",
            Err(e) => super::error_kind(e),
        };
        span.record("outcome", outcome);
        res
    }

    async fn session(&self, user: &MacroUserId, id: &SessionId) -> Result<SessionOutcome> {
        let outcome = self.ports.sessions.outcome(user, id).await?;
        if !matches!(outcome, SessionOutcome::Pending) {
            return Ok(outcome);
        }
        match self.ports.sessions.pending(id).await {
            Ok(session) if self.is_overdue(&session) => {
                self.expire(id).await;
                Ok(SessionOutcome::Expired)
            }
            Ok(_) => Ok(SessionOutcome::Pending),
            // Finished between the two reads: read it again.
            Err(Error::NotFound) => self.ports.sessions.outcome(user, id).await,
            Err(e) => Err(e),
        }
    }

    async fn confirm(&self, user: &MacroUserId, id: &SessionId, code: &str) -> Result<Connection> {
        // Not `connector.confirm`: that is the edge's request span, which
        // the dashboard counts once per confirm.
        let span = tracing::info_span!(
            "connector.confirm_grant",
            session = %session_tag(id),
            provider = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        let res = self
            .confirm_parked(user, id, code)
            .instrument(span.clone())
            .await;
        let outcome = match &res {
            Ok(_) => "connected",
            Err(e) => super::error_kind(e),
        };
        span.record("outcome", outcome);
        res
    }
}

#[async_trait]
impl HostedFlow for ConnectorService {
    async fn page(&self, session: &SessionId, input: Input) -> Result<Screen> {
        let span = tracing::info_span!(
            "connector.page",
            session = %session_tag(session),
            provider = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        async {
            let stored = self.live_session(session).await?;
            if matches!(input, Input::Callback(_)) {
                // Callbacks come in through `callback`, which checks `state`.
                return Err(Error::Invalid("unexpected step; start again".into()));
            }
            if Kept::load(&stored.state)?.finished() {
                tracing::Span::current().record("outcome", "refused");
                return Err(Error::Invalid(PARKED_NOTE.into()));
            }
            self.advance(stored, input).await
        }
        .instrument(span)
        .await
    }

    async fn callback(&self, query: BTreeMap<String, String>) -> Result<Screen> {
        let span = tracing::info_span!(
            "connector.callback",
            session = tracing::field::Empty,
            provider = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        async {
            let Some(state) = query.get(STATE_PARAM) else {
                if query.contains_key(CODE_PARAM) {
                    // An install started from a vendor's marketplace listing:
                    // no flow of ours asked for it, so nothing is exchanged.
                    return self.installed_page();
                }
                return Err(Error::Invalid("this sign-in did not start here".into()));
            };
            let id = session_of_state(state)
                .ok_or_else(|| Error::Invalid("this sign-in did not start here".into()))?;
            tracing::Span::current().record("session", session_tag(&id).as_str());
            let stored = self.live_session(&id).await?;
            let kept = Kept::load(&stored.state)?;
            match &kept.expect_state {
                Some(expected) if same(expected, state) => {}
                _ => {
                    return Err(Error::Invalid(
                        "this sign-in did not start here (state does not match)".into(),
                    ));
                }
            }
            // Consume the state before the method runs, so a replayed or
            // retried callback is refused before it can exchange the code
            // again. (Narrows the window; `set_state` has no compare-and-swap,
            // and `complete` and `fail` cope with losing the finish.)
            let consumed = Kept {
                expect_state: None,
                ..kept
            };
            self.ports.sessions.set_state(&id, consumed.save()?).await?;
            self.advance(stored, Input::Callback(query)).await
        }
        .instrument(span)
        .await
    }
}

impl ConnectorService {
    /// A pending session that hasn't expired. An overdue one is finished
    /// `Expired` on the way.
    async fn live_session(&self, id: &SessionId) -> Result<StoredSession> {
        let session = self.ports.sessions.pending(id).await?;
        if self.is_overdue(&session) {
            self.expire(id).await;
            return Err(Error::Invalid(
                "this sign-in has expired; start again".into(),
            ));
        }
        Ok(session)
    }

    /// Strictly past its expiry.
    pub(super) fn is_overdue(&self, session: &StoredSession) -> bool {
        self.ports.clock.now() > session.expires_at
    }

    /// Finishes a session `Expired`; losing to another finish is fine.
    pub(super) async fn expire(&self, id: &SessionId) -> bool {
        self.ports
            .sessions
            .finish(id, SessionOutcome::Expired)
            .await
            .is_ok()
    }

    fn installed_page(&self) -> Result<Screen> {
        let mut redirect = self.config.public_origin.clone();
        redirect.set_path(INSTALLED_PATH);
        redirect.set_query(None);
        redirect.set_fragment(None);
        tracing::Span::current().record("outcome", "marketplace_install");
        Ok(Screen::Done { redirect })
    }

    /// The service's own OAuth callback URL for `provider`: an alias
    /// origin's when the provider's vendor holds that one.
    fn callback_url(&self, provider: &ProviderId) -> Result<Url> {
        let origin = self
            .config
            .alias_origins
            .iter()
            .find(|a| a.callback_for.contains(provider))
            .map(|a| &a.origin)
            .unwrap_or(&self.config.public_origin);
        Url::parse(&format!("{}{CALLBACK_PATH}", origin_text(origin)))
            .map_err(|_| Error::Unavailable)
    }

    /// One screen: the method's next step, or, when it is done, the end of
    /// the flow.
    async fn advance(&self, session: StoredSession, input: Input) -> Result<Screen> {
        let span = tracing::Span::current();
        let (provider, spec) = self.catalog.for_target(&session.target).await?;
        span.record("provider", provider.0.as_str());
        let kept = Kept::load(&session.state)?;
        let callback = self.callback_url(&provider)?;
        let ctx = ConnectContext {
            session: &session.id,
            user: &session.user,
            scopes: &session.scopes,
            callback: &callback,
            http: &*self.ports.http,
            ids: &*self.ports.ids,
        };
        let from_callback = matches!(input, Input::Callback(_));
        let from_form = matches!(input, Input::Form(_));
        match spec
            .connect
            .advance(&ctx, kept.method_state()?, input)
            .await
        {
            Ok(Advance::Show(step, method)) => {
                self.ports
                    .sessions
                    .set_state(&session.id, Kept::after(&step, &method).save()?)
                    .await?;
                span.record("outcome", "step");
                Ok(Screen::Step(step))
            }
            Ok(Advance::Done(grant)) => {
                let form = if from_form { kept.form } else { None };
                self.complete(&session, &provider, &spec, grant, form).await
            }
            Err(e) if from_callback => {
                // The callback was this flow's own (its `state` matched): the
                // provider declined, or the exchange failed. Either way the
                // flow is over.
                tracing::info!(error = super::error_kind(&e), "connector.connect_failed");
                self.fail(&session, failure_reason(&e)).await
            }
            Err(e) => {
                span.record("outcome", "refused");
                Err(e)
            }
        }
    }

    /// After the method is done: identify, park the grant, redirect with a
    /// confirm code.
    async fn complete(
        &self,
        session: &StoredSession,
        provider: &ProviderId,
        spec: &ProviderSpec,
        grant: Grant,
        form: Option<Vec<Field>>,
    ) -> Result<Screen> {
        let span = tracing::Span::current();
        let config = with_issuing_client(&grant.config, grant.client.as_ref());
        let upstream = SpecUpstream {
            spec,
            config: &config,
            credential: &grant.credential,
            http: &*self.ports.http,
        };
        let identity = match spec.identify.identify(&upstream, &config).await {
            Ok(identity) => identity,
            Err(e) => {
                tracing::info!(error = super::error_kind(&e), "connector.identify_refused");
                if let Some(fields) = form {
                    // A typed credential that doesn't work: ask again. The
                    // session keeps the state from before the submit.
                    span.record("outcome", "form_refused");
                    return Ok(Screen::Step(Step::Form(with_note(fields))));
                }
                return self.fail(session, failure_reason(&e)).await;
            }
        };

        let mut stored_config = grant.config.clone();
        stored_config.0.extend(identity.config.0);
        let code = self.ports.ids.token(CONFIRM_ENTROPY_BYTES);
        let kept = Kept {
            parked: Some(Parked {
                confirm: parked::digest(&code),
                provider: provider.clone(),
                account: identity.account,
                config: stored_config,
                credential: (&grant.credential).into(),
                scopes: grant.scopes,
                client: grant.client,
            }),
            ..Kept::default()
        };
        // Fails if another request finished the session meanwhile: nothing
        // is parked, and the browser sees the error.
        self.ports
            .sessions
            .set_state(&session.id, kept.save()?)
            .await?;
        span.record("outcome", "parked");
        Ok(Screen::Done {
            redirect: back_to_macro(&session.callback_url, &session.id, Some(&code)),
        })
    }

    /// `Connect::confirm`: check the session, the user and the code, then
    /// spend the parked grant and store it.
    async fn confirm_parked(
        &self,
        user: &MacroUserId,
        id: &SessionId,
        code: &str,
    ) -> Result<Connection> {
        let session = match self.ports.sessions.pending(id).await {
            Ok(session) if &session.user == user => session,
            Ok(_) => return Err(Error::NotFound),
            Err(Error::NotFound) => {
                // Finished. Its own user reusing the code is told so; anyone
                // else learns nothing.
                return match self.ports.sessions.outcome(user, id).await? {
                    SessionOutcome::Connected(_) => Err(Error::Invalid(
                        "this connection is already confirmed".into(),
                    )),
                    _ => Err(Error::NotFound),
                };
            }
            Err(e) => return Err(e),
        };
        if self.is_overdue(&session) {
            self.expire(id).await;
            return Err(Error::NotFound);
        }
        let kept = Kept::load(&session.state)?;
        if kept.spent {
            return Err(Error::Invalid(
                "this connection is already confirmed".into(),
            ));
        }
        let Some(parked) = kept.parked else {
            return Err(Error::NotFound);
        };
        tracing::Span::current().record("provider", parked.provider.0.as_str());
        if !same(&parked.confirm, &parked::digest(code)) {
            tracing::info!(kind = "wrong_code", "connector.confirm_refused");
            return Err(Error::Invalid(
                "the confirmation code does not match".into(),
            ));
        }
        // Spend the grant before storing it, so the code works once: a
        // compare-and-swap from the state read above, so of two confirms
        // racing with the right code exactly one spends it and goes on to
        // store; the other is told the code is used.
        let spent = Kept {
            spent: true,
            ..Kept::default()
        };
        let won = self
            .ports
            .sessions
            .swap_state(id, &session.state, spent.save()?)
            .await?;
        if !won {
            tracing::info!(kind = "already_spent", "connector.confirm_refused");
            return Err(Error::Invalid(
                "this connection is already confirmed".into(),
            ));
        }
        let connection = match self.store(user, parked).await {
            Ok(connection) => connection,
            Err(e) => {
                // The grant is spent: end the flow so Macro can start again.
                let reason = "the connection could not be saved; try again".to_owned();
                if let Err(lost) = self
                    .ports
                    .sessions
                    .finish(id, SessionOutcome::Failed { reason })
                    .await
                {
                    tracing::warn!(error = super::error_kind(&lost), "connector.finish_lost");
                }
                return Err(e);
            }
        };
        if let Err(e) = self
            .ports
            .sessions
            .finish(id, SessionOutcome::Connected(connection.clone()))
            .await
        {
            // Expiry finished it first (a racing confirm can't: it lost the
            // swap above). The connection is stored all the same, so Macro is
            // told about it.
            tracing::warn!(error = super::error_kind(&e), "connector.finish_lost");
        }
        self.ports
            .events
            .publish(Event::Connected(connection.clone()))
            .await;
        Ok(connection)
    }

    /// Seal and store a confirmed grant: a reconnect of the same account
    /// keeps its `ConnectionId`.
    async fn store(&self, user: &MacroUserId, parked: Parked) -> Result<Connection> {
        let Parked {
            provider,
            account,
            config,
            credential,
            scopes,
            client,
            ..
        } = parked;
        let credential = Credential::from(credential);
        let existing = self
            .ports
            .connections
            .list(user)
            .await?
            .into_iter()
            .find(|c| c.provider == provider && c.account.id == account.id)
            .map(|c| c.id);
        let id = existing.unwrap_or_else(|| self.ports.ids.connection_id());
        let expires_at = credential.expires_at();
        let sealed = self.ports.vault.seal(user, &id, &credential).await?;
        let row = self
            .ports
            .connections
            .upsert(StoredConnection {
                connection: Connection {
                    id: id.clone(),
                    user: user.clone(),
                    provider,
                    account,
                    scopes,
                    status: Status::Active,
                },
                config,
                sealed,
                client,
                expires_at,
                issued_at: Some(self.ports.clock.now()),
                version: 1,
            })
            .await?;
        if row.connection.id != id {
            // Someone stored the same account under another ID meanwhile:
            // the seal is bound to the ID, so seal again for the kept one.
            self.reseal(&row, &credential, expires_at).await?;
        }
        Ok(row.connection)
    }

    async fn reseal(
        &self,
        row: &StoredConnection,
        credential: &Credential,
        expires_at: Option<u64>,
    ) -> Result<()> {
        let (user, id) = (&row.connection.user, &row.connection.id);
        let sealed = self.ports.vault.seal(user, id, credential).await?;
        if self
            .ports
            .connections
            .swap_sealed(user, id, row.version, sealed, expires_at, row.issued_at)
            .await?
        {
            Ok(())
        } else {
            Err(Error::Unavailable)
        }
    }

    /// Ends the flow as failed and sends the browser back to Macro. A flow
    /// another request already finished goes back to Macro too: the
    /// session's outcome is the first finish.
    async fn fail(&self, session: &StoredSession, reason: String) -> Result<Screen> {
        match self
            .ports
            .sessions
            .finish(&session.id, SessionOutcome::Failed { reason })
            .await
        {
            Ok(()) | Err(Error::Invalid(_)) => {}
            Err(e) => return Err(e),
        }
        tracing::Span::current().record("outcome", "failed");
        Ok(Screen::Done {
            redirect: back_to_macro(&session.callback_url, &session.id, None),
        })
    }
}

/// Macro's callback with the session ID, and the confirm code when the flow
/// parked a grant: its own query is replaced, so nothing else rides along.
fn back_to_macro(callback: &Url, session: &SessionId, confirm: Option<&str>) -> Url {
    let mut url = callback.clone();
    url.set_fragment(None);
    url.set_query(None);
    {
        let mut query = url.query_pairs_mut();
        query.append_pair(SESSION_PARAM, &session.0);
        if let Some(code) = confirm {
            query.append_pair(CONFIRM_PARAM, code);
        }
    }
    url
}

/// Why a flow failed, for `SessionOutcome::Failed`. Fixed text per kind: an
/// error's own message could quote a provider's answer.
fn failure_reason(e: &Error) -> String {
    match e {
        Error::Invalid(_) | Error::NotFound => "the provider refused the connection",
        Error::NeedsReauth(_) => "the provider refused the credential",
        Error::MissingScope { .. } => "the provider did not grant the access needed",
        Error::RateLimited { .. } => "the provider is busy; try again later",
        Error::Unavailable => "the provider could not be reached; try again",
    }
    .to_owned()
}

/// The form again, each secret field (every field, if none is secret)
/// noting why it was refused.
fn with_note(mut fields: Vec<Field>) -> Vec<Field> {
    let any_secret = fields.iter().any(|f| f.secret);
    for f in &mut fields {
        if f.secret || !any_secret {
            f.note = Some(REFUSED_NOTE.to_owned());
        }
    }
    fields
}

/// Constant-time comparison of two `state` values.
fn same(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Sends identify's requests for a connection being set up: the spec's own
/// host lock and signer, the path later calls will take.
struct SpecUpstream<'a> {
    spec: &'a ProviderSpec,
    config: &'a ConnectionConfig,
    credential: &'a Credential,
    http: &'a dyn Transport,
}

#[async_trait]
impl Upstream for SpecUpstream<'_> {
    async fn send(&self, req: http::Request<Bytes>) -> Result<http::Response<Bytes>> {
        let (mut parts, body) = req.into_parts();
        super::call::refuse_dot_segments(parts.uri.path())?;
        let url = self.spec.endpoints.resolve(self.config, &parts.uri)?;
        parts.uri = url
            .as_str()
            .parse()
            .map_err(|_| Error::Invalid("the resolved URL is not a valid URI".into()))?;
        super::call::strip_request_headers(&mut parts.headers);
        let mut req = http::Request::from_parts(parts, body);
        self.spec
            .signer
            .sign(self.credential, self.config, &mut req)?;
        self.http.send(req).await
    }
}

#[cfg(test)]
mod test;
