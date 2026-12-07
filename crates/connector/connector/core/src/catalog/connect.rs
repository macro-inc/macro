//! The shared `ConnectMethod`s: OAuth 2.0 authorization code, app install,
//! and forms. Each is a small state machine over `advance`; what it must
//! remember between screens goes in `FlowState` (stored sealed in the
//! session).

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use super::github::{Minter, OwnerCheck};
use super::oauth::{ClientCredentialsGrant, TokenAnswer, TokenEndpoint, split_scopes};
use super::template::ValueKind;
use super::{invalid, same, scalar};
use crate::conventions::oauth_state;
use crate::model::{
    ClientId, ClientSet, ConnectionConfig, Credential, Error, Field as ShownField, FlowState,
    Grant, Input, Result, Scope, Secret, Step,
};
use crate::ports::outbound::Clock;
use crate::provider::{Advance, ConnectContext, ConnectMethod};
use crate::provider_def::FieldDef;

/// Bytes of entropy in a PKCE verifier (43 characters base64url).
const PKCE_VERIFIER_BYTES: usize = 32;

/// A field to ask for, with the patterns its value must match.
#[derive(Clone, Debug)]
pub(crate) struct Field {
    pub(crate) def: FieldDef,
    /// What the value fills (a host label, a path segment) decides its shape.
    pub(crate) kind: ValueKind,
    /// The definition's own `pattern`, on top of `kind`.
    pub(crate) pattern: Option<Regex>,
}

impl Field {
    fn shown(&self, note: Option<String>) -> ShownField {
        ShownField {
            name: self.def.name.clone(),
            label: self.def.label.clone(),
            secret: self.def.secret,
            config: self.def.config,
            note,
        }
    }

    /// The value as it will be used, or why it is refused.
    fn read(&self, raw: &str) -> std::result::Result<String, String> {
        let v = if self.def.secret {
            raw.to_owned()
        } else {
            self.kind.tidy(raw)
        };
        if v.is_empty() {
            return Err(format!("{} is required", self.def.label));
        }
        if !self.def.secret && !self.kind.check(&v) {
            return Err(format!("Enter a valid {}", self.kind.describe()));
        }
        if self.pattern.as_ref().is_some_and(|p| !p.is_match(&v)) {
            return Err(format!("This is not a valid {}", self.def.label));
        }
        Ok(v)
    }
}

/// What every method remembers between screens.
#[derive(Debug, Default, Serialize, Deserialize)]
struct Flow {
    stage: Stage,
    #[serde(default)]
    state: String,
    #[serde(default)]
    verifier: Option<String>,
    /// Values typed on an earlier screen (a shop).
    #[serde(default)]
    values: BTreeMap<String, String>,
    /// The scopes asked for, in case the server doesn't say what it granted.
    #[serde(default)]
    scopes: Vec<Scope>,
    /// The client the consent was asked for; the code is exchanged as it,
    /// even if the provider's current client rotated in between.
    #[serde(default)]
    client: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
enum Stage {
    #[default]
    New,
    Asked,
    Redirected,
}

impl Flow {
    fn load(s: &FlowState) -> Result<Flow> {
        if s.0.is_empty() {
            return Ok(Flow::default());
        }
        serde_json::from_slice(&s.0)
            .map_err(|_| invalid("this connect link is broken; start again"))
    }

    fn save(&self) -> Result<FlowState> {
        serde_json::to_vec(self)
            .map(FlowState)
            .map_err(|_| Error::Unavailable)
    }
}

fn show(step: Step, flow: &Flow) -> Result<Advance> {
    Ok(Advance::Show(step, flow.save()?))
}

/// The form for `fields`, with `notes` under the fields they name.
fn form_step(fields: &[Field], notes: &BTreeMap<String, String>) -> Step {
    Step::Form(
        fields
            .iter()
            .map(|f| f.shown(notes.get(&f.def.name).cloned()))
            .collect(),
    )
}

/// Reads submitted fields: all required, each tidied and checked. Returns
/// the clean values and the config to save (fields marked `config`), or the
/// notes to show under the refused fields.
fn read_fields(
    fields: &[Field],
    form: &BTreeMap<String, Secret>,
) -> std::result::Result<(BTreeMap<String, String>, ConnectionConfig), BTreeMap<String, String>> {
    let (mut values, mut config, mut notes) = (
        BTreeMap::new(),
        ConnectionConfig::default(),
        BTreeMap::new(),
    );
    for f in fields {
        let raw = form
            .get(&f.def.name)
            .map(|s| s.0.as_str())
            .unwrap_or_default();
        match f.read(raw) {
            Ok(v) => {
                if f.def.config {
                    config.0.insert(f.def.name.clone(), v.clone());
                }
                values.insert(f.def.name.clone(), v);
            }
            Err(note) => {
                notes.insert(f.def.name.clone(), note);
            }
        }
    }
    if notes.is_empty() {
        Ok((values, config))
    } else {
        Err(notes)
    }
}

/// Checks the callback's `state` before anything else in it is trusted.
fn check_state<'a>(
    flow: &Flow,
    q: &'a BTreeMap<String, String>,
) -> Result<&'a BTreeMap<String, String>> {
    match q.get("state") {
        Some(s) if !flow.state.is_empty() && same(s, &flow.state) => {}
        _ => {
            return Err(invalid(
                "this sign-in did not start here (state does not match)",
            ));
        }
    }
    if let Some(e) = q.get("error") {
        return Err(invalid(format!("the provider refused: {e}")));
    }
    Ok(q)
}

/// How an authorize request writes its scopes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScopeJoin {
    /// Space-separated (RFC 6749).
    Space,
    /// Comma-separated (Linear).
    Comma,
}

impl ScopeJoin {
    fn separator(self) -> &'static str {
        match self {
            ScopeJoin::Space => " ",
            ScopeJoin::Comma => ",",
        }
    }
}

// =====================================================================
// OAuth 2.0 authorization code
// =====================================================================

/// `Oauth2Code`. Screens: [ask_first form] → consent redirect → callback.
pub(crate) struct OauthCode {
    pub(crate) authorize: super::template::UrlTemplate,
    pub(crate) token: TokenEndpoint,
    /// New grants use `clients.current`.
    pub(crate) clients: ClientSet,
    /// Used when the caller asks for none.
    pub(crate) default_scopes: Vec<Scope>,
    pub(crate) scope_join: ScopeJoin,
    pub(crate) pkce: bool,
    pub(crate) params: Vec<(String, String)>,
    pub(crate) ask_first: Vec<Field>,
    /// Config to save from the token response: key, pointer, value shape.
    pub(crate) token_config: Vec<(String, String, ValueKind)>,
    pub(crate) clock: Arc<dyn Clock>,
}

impl OauthCode {
    fn redirect(
        &self,
        ctx: &ConnectContext<'_>,
        values: BTreeMap<String, String>,
    ) -> Result<Advance> {
        let scopes: Vec<Scope> = if ctx.scopes.is_empty() {
            self.default_scopes.clone()
        } else {
            ctx.scopes.to_vec()
        };
        let comma = self.scope_join == ScopeJoin::Comma;
        if scopes.iter().any(|s| {
            s.0.is_empty() || s.0.contains(char::is_whitespace) || (comma && s.0.contains(','))
        }) {
            return Err(invalid("a scope may not be empty or contain a separator"));
        }
        let mut flow = Flow {
            stage: Stage::Redirected,
            state: oauth_state(ctx.session, ctx.ids),
            values,
            scopes,
            client: Some(self.clients.current.id.0.clone()),
            ..Flow::default()
        };
        let mut url = self.authorize.fill(&flow.values)?;
        {
            let mut q = url.query_pairs_mut();
            q.append_pair("response_type", "code")
                .append_pair("client_id", &self.clients.current.id.0)
                .append_pair("redirect_uri", ctx.callback.as_str())
                .append_pair("state", &flow.state);
            if !flow.scopes.is_empty() {
                let joined = flow
                    .scopes
                    .iter()
                    .map(|s| s.0.as_str())
                    .collect::<Vec<_>>()
                    .join(self.scope_join.separator());
                q.append_pair("scope", &joined);
            }
            if self.pkce {
                let verifier = ctx.ids.token(PKCE_VERIFIER_BYTES);
                q.append_pair(
                    "code_challenge",
                    &URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes())),
                )
                .append_pair("code_challenge_method", "S256");
                flow.verifier = Some(verifier);
            }
            for (k, v) in &self.params {
                q.append_pair(k, v);
            }
        }
        show(Step::Redirect(url), &flow)
    }

    async fn finish(
        &self,
        ctx: &ConnectContext<'_>,
        flow: Flow,
        q: &BTreeMap<String, String>,
    ) -> Result<Advance> {
        let code = check_state(&flow, q)?
            .get("code")
            .ok_or_else(|| invalid("the provider sent no code"))?;
        let mut params = vec![
            ("grant_type", "authorization_code"),
            ("code", code.as_str()),
            ("redirect_uri", ctx.callback.as_str()),
        ];
        if let Some(v) = &flow.verifier {
            params.push(("code_verifier", v));
        }
        let client = match &flow.client {
            Some(id) => self
                .clients
                .by_id(&ClientId(id.clone()))
                .ok_or_else(|| invalid("this sign-in's OAuth client is gone; start again"))?,
            None => &self.clients.current,
        };
        let tokens = match self
            .token
            .post(&flow.values, client, &params, ctx.http)
            .await?
        {
            TokenAnswer::Tokens(t) => t,
            TokenAnswer::Refused(e) => {
                return Err(invalid(format!("the provider refused the sign-in: {e}")));
            }
        };
        let mut config: BTreeMap<String, String> = self
            .ask_first
            .iter()
            .filter(|f| f.def.config)
            .filter_map(|f| Some((f.def.name.clone(), flow.values.get(&f.def.name)?.clone())))
            .collect();
        for (key, pointer, kind) in &self.token_config {
            let v = tokens
                .body
                .pointer(pointer)
                .and_then(scalar)
                .ok_or_else(|| invalid(format!("the token response has no `{key}`")))?;
            kind.checked(key, &v)?;
            config.insert(key.clone(), v);
        }
        let scopes = match tokens.scope.as_deref() {
            Some(s) => split_scopes(s),
            None => flow.scopes.clone(),
        };
        Ok(Advance::Done(Grant {
            credential: tokens.into_credential(self.clock.now(), None),
            config: ConnectionConfig(config),
            scopes,
            client: Some(client.id.clone()),
        }))
    }
}

#[async_trait]
impl ConnectMethod for OauthCode {
    async fn advance(
        &self,
        ctx: &ConnectContext<'_>,
        state: FlowState,
        input: Input,
    ) -> Result<Advance> {
        let flow = Flow::load(&state)?;
        let asked = Flow {
            stage: Stage::Asked,
            ..Flow::default()
        };
        match (flow.stage, input) {
            (Stage::New, Input::Start) if !self.ask_first.is_empty() => {
                show(form_step(&self.ask_first, &BTreeMap::new()), &asked)
            }
            (Stage::New, Input::Start) => self.redirect(ctx, BTreeMap::new()),
            (Stage::Asked, Input::Form(form)) => match read_fields(&self.ask_first, &form) {
                Ok((values, _)) => self.redirect(ctx, values),
                Err(notes) => show(form_step(&self.ask_first, &notes), &asked),
            },
            (Stage::Redirected, Input::Callback(q)) => self.finish(ctx, flow, &q).await,
            _ => Err(invalid("unexpected step; start again")),
        }
    }
}

// =====================================================================
// App install (GitHub App style)
// =====================================================================

/// Config key an app install saves.
pub(crate) const INSTALLATION_ID: &str = "installation_id";

/// `AppInstall`. Screens: install page → callback with `installation_id` and
/// `code` → check the user can reach it → mint the first token.
pub(crate) struct AppInstall {
    pub(crate) install: Url,
    pub(crate) owner: OwnerCheck,
    pub(crate) minter: Arc<Minter>,
}

#[async_trait]
impl ConnectMethod for AppInstall {
    async fn advance(
        &self,
        ctx: &ConnectContext<'_>,
        state: FlowState,
        input: Input,
    ) -> Result<Advance> {
        let flow = Flow::load(&state)?;
        match (flow.stage, input) {
            (Stage::New, Input::Start) => {
                let flow = Flow {
                    stage: Stage::Redirected,
                    state: oauth_state(ctx.session, ctx.ids),
                    ..Flow::default()
                };
                let mut url = self.install.clone();
                url.query_pairs_mut().append_pair("state", &flow.state);
                show(Step::Redirect(url), &flow)
            }
            (Stage::Redirected, Input::Callback(q)) => {
                let q = check_state(&flow, &q)?;
                let id = q
                    .get(INSTALLATION_ID)
                    .ok_or_else(|| invalid("the provider sent no installation"))?;
                ValueKind::Numeric.checked(INSTALLATION_ID, id)?;
                let code = q
                    .get("code")
                    .ok_or_else(|| invalid("the provider sent no sign-in code"))?;
                self.owner.verify(code, id, ctx.http).await?;
                let config =
                    ConnectionConfig(BTreeMap::from([(INSTALLATION_ID.to_owned(), id.clone())]));
                let credential = self
                    .minter
                    .mint(&config.0, ctx.http)
                    .await?
                    .ok_or_else(|| invalid("the installation is suspended or gone"))?;
                Ok(Advance::Done(Grant {
                    credential,
                    config,
                    scopes: vec![],
                    client: None,
                }))
            }
            _ => Err(invalid("unexpected step; start again")),
        }
    }
}

// =====================================================================
// Forms
// =====================================================================

/// Which credential a form makes, and from which fields.
pub(crate) enum FormShape {
    /// The one non-config field.
    Key(String),
    /// `username`, `password`.
    Basic,
    /// `key_id`, `secret`.
    SigningSecret,
    /// `client_id`, `client_secret`: exchanged for a token right away.
    ClientCredentials(ClientCredentialsGrant),
}

/// `Form`. Screens: the form, shown again with a note under each refused
/// value. The credential is not tested here: the core's identify call does
/// that before anything is saved.
pub(crate) struct FormMethod {
    pub(crate) fields: Vec<Field>,
    pub(crate) shape: FormShape,
}

#[async_trait]
impl ConnectMethod for FormMethod {
    async fn advance(
        &self,
        ctx: &ConnectContext<'_>,
        state: FlowState,
        input: Input,
    ) -> Result<Advance> {
        let flow = Flow::load(&state)?;
        let asked = Flow {
            stage: Stage::Asked,
            ..Flow::default()
        };
        let form = match (flow.stage, input) {
            (Stage::New, Input::Start) => {
                return show(form_step(&self.fields, &BTreeMap::new()), &asked);
            }
            (Stage::Asked, Input::Form(form)) => form,
            _ => return Err(invalid("unexpected step; start again")),
        };
        let (mut values, config) = match read_fields(&self.fields, &form) {
            Ok(read) => read,
            Err(notes) => return show(form_step(&self.fields, &notes), &asked),
        };
        let mut take = |name: &str| values.remove(name).ok_or(Error::Unavailable);
        let credential = match &self.shape {
            FormShape::Key(name) => Credential::Key(Secret(take(name)?)),
            FormShape::Basic => Credential::Basic {
                username: take("username")?,
                password: Secret(take("password")?),
            },
            FormShape::SigningSecret => Credential::SigningSecret {
                key_id: take("key_id")?,
                secret: Secret(take("secret")?),
            },
            FormShape::ClientCredentials(cc) => {
                let client_id = take("client_id")?;
                let secret = Secret(take("client_secret")?);
                match cc.mint(&config.0, &client_id, &secret, ctx.http).await? {
                    Some(c) => c,
                    None => {
                        let notes = BTreeMap::from([(
                            "client_secret".to_owned(),
                            "The client ID or secret was refused".to_owned(),
                        )]);
                        return show(form_step(&self.fields, &notes), &asked);
                    }
                }
            }
        };
        Ok(Advance::Done(Grant {
            credential,
            config,
            scopes: vec![],
            client: None,
        }))
    }
}
