//! The vendor's OAuth callback: the code exchanged, the grant sealed and
//! stored, and the user sent back to the customer.

use connect_registry::ClientRegistration;
use uuid::Uuid;

use tracing::Instrument as _;

use crate::domain::{
    REAUTH_REPLACED_BY_NEW_CONSENT,
    funnel::{FunnelStep, attempt_id},
};
use connect_core::domain::{Error, Grant};

use super::{
    OAuthService,
    authorize::same_issuer,
    clients::registration_name,
    contexts::{api_key_context, slack_bot_context, state_context},
    grants::{API_ISSUER, API_ROW_SUFFIX, account_digest, base_app_id, token_user},
    models::{ApiExchange, OAuthState, SealedSlackBot, SlackInstall, TakenState},
    refresh::known_refresh_lifetime,
    urls::return_url,
};
use crate::domain::trace::{continue_trace, link_trace, log_error};

/// Where a callback sends the user, and what its span logs as the outcome.
struct CallbackEnd {
    redirect: String,
    traceparent: Option<String>,
    outcome: &'static str,
}

impl OAuthService {
    /// Finishes a connect from the vendor's callback. Its span continues the
    /// trace of the authorize step that sent the user to the vendor, and
    /// links to it: the state is taken first, so the span is parented before
    /// it starts.
    pub async fn callback(
        &self,
        state: &str,
        code: Option<&str>,
        vendor_error: Option<&str>,
        issuer: Option<&str>,
    ) -> Result<(String, Option<String>), Error> {
        let taken = if state.contains('\0') {
            Err(Error::InvalidState)
        } else {
            self.repository
                .take_state(state)
                .await
                .and_then(|taken| taken.ok_or(Error::InvalidState))
        };
        let span = tracing::info_span!(
            "connect.callback",
            app_id = tracing::field::Empty,
            registration_kind = tracing::field::Empty,
            connect_attempt = tracing::field::Empty,
            connection_id = tracing::field::Empty,
            outcome = tracing::field::Empty,
        );
        if let Ok(taken) = &taken {
            let state = taken.state();
            continue_trace(&span, state.traceparent.as_deref());
            link_trace(&span, state.traceparent.as_deref());
            if let Some(token) = &state.session_token {
                span.record("connect_attempt", attempt_id(token));
            }
        }
        let result = self
            .callback_inner(taken, code, vendor_error, issuer)
            .instrument(span.clone())
            .await;
        // Recorded once, here: tracing's log output appends every record of
        // a field, so a placeholder outcome would print beside the real one.
        span.record(
            "outcome",
            match &result {
                Ok(CallbackEnd { outcome, .. }) => outcome,
                Err(_) => "error",
            },
        );
        log_error(&span, &result);
        result.map(|end| (end.redirect, end.traceparent))
    }

    async fn callback_inner(
        &self,
        taken: Result<TakenState, Error>,
        code: Option<&str>,
        vendor_error: Option<&str>,
        issuer: Option<&str>,
    ) -> Result<CallbackEnd, Error> {
        let (state, failure) = match taken? {
            TakenState::Valid(state) => (state, None),
            TakenState::Expired(state) => (state, Some("expired_state")),
            TakenState::Reused(state) => {
                if self.repository.connection_active_since(&state).await? {
                    return Ok(CallbackEnd {
                        redirect: return_url(&state.redirect_url, &state.app_id, None)?,
                        traceparent: state.traceparent,
                        outcome: "connected",
                    });
                }
                (state, Some("reused_state"))
            }
        };
        tracing::Span::current().record("app_id", state.app_id.as_str());
        tracing::Span::current().record("registration_kind", registration_name(state.kind));
        let returned = failure
            .or(vendor_error)
            .or(code.is_none().then_some("missing_code"));
        self.funnel_state(&state, FunnelStep::Returned, returned, None, None)
            .await;
        let outcome: Result<(), String> = if let Some(reason) = failure.or(vendor_error) {
            Err(reason.to_owned())
        } else if let Some(code) = code {
            let finished = if issuer.is_some_and(|issuer| !same_issuer(issuer, &state.issuer)) {
                tracing::warn!("OAuth callback from another issuer");
                Err(Error::OAuth)
            } else {
                self.finish_callback(&state, code).await
            };
            match finished {
                Ok(Some(next)) => {
                    return Ok(CallbackEnd {
                        redirect: next,
                        traceparent: state.traceparent,
                        outcome: "redirected",
                    });
                }
                Ok(None) => Ok(()),
                Err(error) => {
                    tracing::warn!(error = ?error, "OAuth callback failed");
                    Err("exchange_failed".to_owned())
                }
            }
        } else {
            Err("missing_code".to_owned())
        };
        if let Err(reason) = &outcome {
            self.funnel_state(&state, FunnelStep::Failed, Some(reason), None, None)
                .await;
        }
        let redirect = return_url(
            &state.redirect_url,
            &state.app_id,
            outcome.as_ref().err().map(String::as_str),
        )?;
        Ok(CallbackEnd {
            redirect,
            traceparent: state.traceparent,
            outcome: if outcome.is_ok() {
                "connected"
            } else {
                "error"
            },
        })
    }

    /// Saves the grant. Some(url) when the app's API consent comes next.
    async fn finish_callback(
        &self,
        state: &OAuthState,
        code: &str,
    ) -> Result<Option<String>, Error> {
        let app = self.app(base_app_id(&state.app_id))?;
        let own = match &state.tenant {
            Some(tenant) if state.kind == ClientRegistration::CustomerApp => self
                .attempt_tenant_client(
                    app,
                    state.customer_id,
                    tenant,
                    state.session_token.as_deref(),
                    Some(&state.client_id),
                )
                .await?
                .map(|record| (tenant, record)),
            _ => None,
        };
        let client = match &own {
            Some((tenant, record)) => {
                self.open_tenant_client(state.customer_id, app.id.as_str(), tenant, record)
                    .await?
            }
            None => self.client_for_state(state).await?,
        };
        let verifier = self
            .cipher
            .open(
                state.customer_id,
                state_context(&state.state),
                &state.verifier,
            )
            .await?;
        let api_leg = state.issuer == API_ISSUER;
        let exchanged = if api_leg {
            let api = app.api.as_ref().ok_or(Error::OAuth)?;
            self.provider
                .api_exchange(api, &self.callback_url(app.id.as_str()), &client, code)
                .await?
        } else {
            let server_url = if let Some((_, record)) = &own {
                record.mcp_url.clone()
            } else if let Some(tenant) = &state.tenant {
                app.mcp_url_for(Some(tenant))
            } else {
                self.server_url(app, state.customer_id, &state.user_id, None)
                    .await?
            };
            self.provider
                .exchange(
                    &server_url,
                    &self.redirect_uri(app, state.customer_id, state.kind),
                    &client,
                    &verifier.access_token,
                    code,
                    &app.scopes,
                )
                .await?
        };
        let ApiExchange {
            mut grant,
            slack_install,
            mut account,
            workspace,
        } = exchanged;
        if !api_leg {
            known_refresh_lifetime(app, None, &mut grant);
        }
        // workers-oauth-provider's tokens name the vendor user, who is what a
        // new consent's revocation goes by. Never logged.
        if !api_leg && app.client_per_customer() && account.is_none() {
            account = token_user(&grant.access_token).map(str::to_owned);
        }
        let replaces = !api_leg && app.consent_ends_older_grants() && account.is_some();
        let mut pending = self.repository.lock_connection(state).await?;
        let envelope = self
            .cipher
            .seal(state.customer_id, pending.id(), &grant)
            .await?;
        pending.save(state, &grant, &envelope).await?;
        let bot = match slack_install {
            Some(install) => Some(
                self.seal_slack_bot(state.customer_id, pending.id(), install)
                    .await?,
            ),
            None => None,
        };
        pending.save_slack_bot(bot.as_ref()).await?;
        pending
            .save_vendor_account(account.as_deref().map(account_digest).as_deref())
            .await?;
        // The key pasted before this consent becomes the user's, beside the
        // MCP grant, now that the consent proved who they are at the vendor.
        if app.api_key.is_some()
            && !api_leg
            && let Some(token) = &state.session_token
            && let Some(sealed) = pending.take_api_key(token).await?
        {
            let key = self
                .cipher
                .open(state.customer_id, api_key_context(token), &sealed)
                .await?;
            let key_connection_id = Uuid::now_v7();
            let envelope = self
                .cipher
                .seal(state.customer_id, key_connection_id, &key)
                .await?;
            pending
                .save_api_key(
                    state,
                    &format!("{}{API_ROW_SUFFIX}", app.id),
                    key_connection_id,
                    &envelope,
                )
                .await?;
        }
        let connection_id = pending.id();
        tracing::Span::current().record("connection_id", tracing::field::display(connection_id));
        pending.commit().await?;
        self.funnel_state(
            state,
            FunnelStep::Installed,
            None,
            workspace.as_deref(),
            Some(connection_id),
        )
        .await;
        if replaces {
            // The vendor has just ended the grants this vendor user gave the
            // customer's client before. Only another of the customer's users
            // can hold one: every customer has its own client.
            match self
                .repository
                .replace_account_connections(connection_id, REAUTH_REPLACED_BY_NEW_CONSENT)
                .await
            {
                Ok(0) => {}
                Ok(replaced) => {
                    tracing::info!(replaced, "new consent replaced older connections")
                }
                Err(error) => {
                    tracing::warn!(error = ?error, "marking replaced connections failed")
                }
            }
        }
        if bot.is_some()
            && let Some(home) = &self.slack_home
        {
            home.connected(state.customer_id, state.user_id.clone());
        }
        match app.api.as_ref().filter(|_| !api_leg) {
            Some(api) => self
                .api_authorize(
                    app,
                    api,
                    state.customer_id,
                    state.user_id.clone(),
                    format!("{}{API_ROW_SUFFIX}", app.id),
                    state.redirect_url.clone(),
                    state.traceparent.clone(),
                    None,
                )
                .await
                .map(Some),
            None => Ok(None),
        }
    }

    async fn seal_slack_bot(
        &self,
        customer_id: Uuid,
        connection_id: Uuid,
        install: SlackInstall,
    ) -> Result<SealedSlackBot, Error> {
        // The cipher seals grants; the bot token rides in one's access token.
        let carrier = Grant {
            access_token: install.token.to_string(),
            refresh_token: None,
            token_type: "bot".into(),
            expires_at: None,
            scopes: vec![],
            refresh_by: None,
        };
        let envelope = self
            .cipher
            .seal(customer_id, slack_bot_context(connection_id), &carrier)
            .await?;
        Ok(SealedSlackBot {
            connection_id,
            team_id: install.team_id,
            slack_user_id: install.slack_user_id,
            envelope,
        })
    }
}

/// What a callback answers, decided from its query alone.
#[derive(Debug, PartialEq, Eq)]
pub enum CallbackRequest<'a> {
    /// A connect session's callback: the flow decides, by this state.
    Flow(&'a str),
    /// An install started on the vendor's side (a marketplace listing): a
    /// code and no state. No customer or user to bind it to, so the code is
    /// never exchanged, stored, logged, or shown.
    Installed,
    /// No state and nothing installed: some vendors drop `state` when the
    /// user declines, and there is no customer to send them back to.
    Expired,
}

impl<'a> CallbackRequest<'a> {
    /// Classifies a callback by its `state`, `code` and `error` parameters.
    pub fn classify(state: Option<&'a str>, code: Option<&str>, error: Option<&str>) -> Self {
        match (state, code, error) {
            (Some(state), _, _) => Self::Flow(state),
            (None, Some(code), None) if !code.is_empty() => Self::Installed,
            (None, _, _) => Self::Expired,
        }
    }
}

#[cfg(test)]
mod test;
