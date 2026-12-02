//! A teammate computer's time on the teammate bill: each awake minute is a
//! `computer.time.standard` event in the usage ledger (`crates/usage_ledger`),
//! as the agent's creator's usage kept per agent, and the rate is read from
//! its list price for the web.
//!
//! - [`LedgerAwakeMeter`]: the operator's `AwakeMeter`.
//! - `GET /computers/teammate-rate`: the rate a teammate's computer is billed
//!   at now, for any signed-in account. The web shows it; it never keeps
//!   its own copy.

#[cfg(test)]
mod test;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use agent_credentials::AgentCreators;
use agent_credentials::rollout::PgAgentCreators;
use axum::extract::{FromRef, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use chrono::{DateTime, SecondsFormat, Utc};
use hosted_runtimes::domain::ports::AwakeMeter;
use hosted_runtimes::domain::usage::TeammateComputer;
use macro_authorization::{
    AccountHolderOrInternal, MacroAuthorizationExtractor, MacroAuthorizationService,
    MacroAuthorizationState,
};
use usage_ledger::domain::models::{
    EntityRef, EntityType, IdempotencyKey, ListPrice, NewUsage, Sku,
};
use usage_ledger::domain::ports::{UsageLedger, UsagePrices};
use usage_ledger::outbound::pg::PgUsageLedger;

/// The idempotency key of a computer's awake minute: one event per computer
/// per minute, whichever replica or pass records it.
fn minute_key(computer: &TeammateComputer, minute: DateTime<Utc>) -> String {
    format!(
        "computer:{}:{}",
        computer.computer_id,
        minute.to_rfc3339_opts(SecondsFormat::Secs, true)
    )
}

/// Records awake minutes in the usage ledger, paid by each agent's creator
/// (its team's owner when that account is gone).
pub(crate) struct LedgerAwakeMeter<Ledger, Creators> {
    ledger: Ledger,
    creators: Creators,
}

impl LedgerAwakeMeter<PgUsageLedger, PgAgentCreators> {
    /// The meter over MacroDB.
    pub(crate) fn new(pool: sqlx::PgPool) -> Self {
        Self {
            ledger: PgUsageLedger::new(pool.clone()),
            creators: PgAgentCreators::new(pool),
        }
    }
}

impl<Ledger, Creators> LedgerAwakeMeter<Ledger, Creators>
where
    Ledger: UsageLedger,
    Creators: AgentCreators + 'static,
{
    async fn bill(
        &self,
        minute: DateTime<Utc>,
        computer: &TeammateComputer,
    ) -> Result<(), rootcause::Report> {
        let payer = self
            .creators
            .creator_of(&computer.agent)
            .await?
            .ok_or_else(|| rootcause::report!("an awake teammate computer's agent has no seat"))?;
        let key = IdempotencyKey::new(&minute_key(computer, minute))
            .map_err(|error| rootcause::report!("{error}"))?;
        self.ledger
            .record(NewUsage {
                key,
                sku: Sku::ComputerTimeStandard,
                quantity: 1,
                occurred_at: minute,
                team_id: Some(computer.team_id),
                user_id: payer,
                agent_user_id: Some(computer.agent.clone()),
                entity: EntityRef {
                    entity_type: EntityType::Computer,
                    entity_id: computer.computer_id.to_string(),
                },
            })
            .await
            .map(|_| ())
            .map_err(|error| rootcause::report!("{error}"))
    }
}

impl<Ledger, Creators> AwakeMeter for LedgerAwakeMeter<Ledger, Creators>
where
    Ledger: UsageLedger,
    Creators: AgentCreators + 'static,
{
    fn awake<'a>(
        &'a self,
        minute: DateTime<Utc>,
        computers: &'a [TeammateComputer],
    ) -> Pin<Box<dyn Future<Output = Result<(), rootcause::Report>> + Send + 'a>> {
        Box::pin(async move {
            // Each computer's minute on its own: one failing is retried, with
            // the rest, on the next pass, and their keys record them once.
            let results = futures::future::join_all(
                computers.iter().map(|computer| self.bill(minute, computer)),
            )
            .await;
            let failed = results.iter().filter(|result| result.is_err()).count();
            match results.into_iter().find_map(Result::err) {
                Some(first) => Err(rootcause::report!(
                    "{failed} of {} awake minutes were not billed; the first: {first:?}",
                    computers.len()
                )),
                None => Ok(()),
            }
        })
    }
}

pub struct RateState<Auth> {
    prices: Arc<PgUsageLedger>,
    authorization_state: MacroAuthorizationState<Auth>,
}

impl<Auth> Clone for RateState<Auth> {
    fn clone(&self) -> Self {
        Self {
            prices: Arc::clone(&self.prices),
            authorization_state: self.authorization_state.clone(),
        }
    }
}

impl<Auth> FromRef<RateState<Auth>> for MacroAuthorizationState<Auth> {
    fn from_ref(state: &RateState<Auth>) -> Self {
        state.authorization_state.clone()
    }
}

/// `GET /computers/teammate-rate` over the ledger's prices.
pub(crate) fn rate_router<Auth: MacroAuthorizationService>(
    pool: sqlx::PgPool,
    authorization_state: MacroAuthorizationState<Auth>,
) -> Router {
    Router::new()
        .route("/computers/teammate-rate", get(teammate_rate::<Auth>))
        .with_state(RateState {
            prices: Arc::new(PgUsageLedger::new(pool)),
            authorization_state,
        })
}

/// Why the rate could not be read.
#[derive(Debug, Clone, Copy, thiserror::Error, serde::Serialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case", tag = "error")]
pub enum RateError {
    /// No list price is in effect: a deployment fault (500).
    #[error("a teammate computer has no list price in effect")]
    Unpriced,
    /// The ledger could not be read (503).
    #[error("the teammate computer rate could not be read")]
    Unavailable,
}

impl IntoResponse for RateError {
    fn into_response(self) -> Response {
        let status = match self {
            Self::Unpriced => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        };
        (status, Json(self)).into_response()
    }
}

/// The rate a teammate's computer is billed now.
#[utoipa::path(
    get,
    tag = "computers",
    operation_id = "teammate_computer_rate",
    path = "/computers/teammate-rate",
    responses(
        (status = 200, body = ListPrice),
        (status = 500, body = RateError),
        (status = 503, body = RateError),
    )
)]
#[tracing::instrument(
    name = "computer.teammate_rate.read",
    skip_all,
    fields(error.detail = tracing::field::Empty),
    err
)]
pub async fn teammate_rate<Auth: MacroAuthorizationService>(
    State(state): State<RateState<Auth>>,
    _caller: MacroAuthorizationExtractor<Auth, AccountHolderOrInternal>,
) -> Result<Json<ListPrice>, RateError> {
    match state
        .prices
        .list_price(Sku::ComputerTimeStandard, Utc::now())
        .await
    {
        Ok(Some(price)) => Ok(Json(price)),
        Ok(None) => Err(RateError::Unpriced),
        Err(error) => {
            // Logged once, by `err`, with the ledger's error on the span.
            tracing::Span::current().record("error.detail", tracing::field::debug(&error));
            Err(RateError::Unavailable)
        }
    }
}
