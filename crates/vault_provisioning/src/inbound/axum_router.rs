//! `PUT`/`GET /internal/teams/{team_id}/vault`, for the document storage
//! service only: it holds this service's dedicated internal key.
use crate::domain::{
    models::{ProvisionError, Readiness, TeamId, UnavailableCause},
    ports::TeamVaults,
};
use axum::{
    Json, Router,
    extract::{FromRef, Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::put,
};
use macro_authorization::{
    InternalOnly, MacroAuthorizationExtractor, MacroAuthorizationService, MacroAuthorizationState,
};
use serde::{Deserialize, Serialize};
use std::{sync::Arc, time::Duration};
use uuid::Uuid;

/// The longest provisioning budget a caller may ask for.
const MAX_BUDGET: Duration = Duration::from_secs(30);

/// Router state.
pub struct VaultRouterState<Vaults, Authorization> {
    vaults: Arc<Vaults>,
    authorization: MacroAuthorizationState<Authorization>,
}

impl<Vaults, Authorization> VaultRouterState<Vaults, Authorization> {
    /// State over the provisioner and the internal-key authorization.
    pub fn new(vaults: Arc<Vaults>, authorization: MacroAuthorizationState<Authorization>) -> Self {
        Self {
            vaults,
            authorization,
        }
    }
}

impl<Vaults, Authorization> Clone for VaultRouterState<Vaults, Authorization> {
    fn clone(&self) -> Self {
        Self {
            vaults: self.vaults.clone(),
            authorization: self.authorization.clone(),
        }
    }
}

impl<Vaults, Authorization> FromRef<VaultRouterState<Vaults, Authorization>>
    for MacroAuthorizationState<Authorization>
{
    fn from_ref(state: &VaultRouterState<Vaults, Authorization>) -> Self {
        state.authorization.clone()
    }
}

/// The team vault routes.
pub fn vault_router<Vaults, Authorization, Outer>(
    state: VaultRouterState<Vaults, Authorization>,
) -> Router<Outer>
where
    Vaults: TeamVaults + 'static,
    Authorization: MacroAuthorizationService,
    Outer: Clone + Send + Sync + 'static,
{
    Router::new()
        .route(
            "/internal/teams/{team_id}/vault",
            put(provision::<Vaults, Authorization>).get(inspect::<Vaults, Authorization>),
        )
        .with_state(state)
}

/// `PUT` body. The budget is relative, so the two services' clocks never
/// have to agree; the caller subtracts its own margin before sending it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvisionRequest {
    /// How long, from receipt, the namespace may still be created.
    pub deadline_ms: u64,
}

/// A team vault's state as the routes report it.
#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum VaultResponse {
    /// No namespace.
    Absent,
    /// Some pieces are missing.
    Partial,
    /// Ready; `created` only on `PUT`, true when this call wrote anything.
    Ready {
        /// Whether this call wrote anything.
        #[serde(skip_serializing_if = "Option::is_none")]
        created: Option<bool>,
    },
    /// A piece exists and differs from the spec; nothing was changed.
    Incompatible {
        /// The piece, such as `jwt_config`.
        piece: &'static str,
    },
    /// Not possible now; the caller may retry.
    Unavailable {
        /// `deadline`, `busy`, `openbao`, or `signer`.
        reason: &'static str,
    },
}

impl VaultResponse {
    /// `PUT` answers an incompatible piece with 409; `GET` reports it as a state.
    fn respond(self, refuses_incompatible: bool) -> Response {
        let status = match self {
            Self::Unavailable { .. } => StatusCode::SERVICE_UNAVAILABLE,
            Self::Incompatible { .. } if refuses_incompatible => StatusCode::CONFLICT,
            Self::Absent | Self::Partial | Self::Ready { .. } | Self::Incompatible { .. } => {
                StatusCode::OK
            }
        };
        (status, Json(self)).into_response()
    }
}

impl From<ProvisionError> for VaultResponse {
    fn from(error: ProvisionError) -> Self {
        match error {
            ProvisionError::Incompatible(piece) => Self::Incompatible {
                piece: piece.as_str(),
            },
            ProvisionError::DeadlinePassed => Self::Unavailable { reason: "deadline" },
            ProvisionError::NamespaceBusy => Self::Unavailable { reason: "busy" },
            ProvisionError::Unavailable(UnavailableCause::Signer) => {
                Self::Unavailable { reason: "signer" }
            }
            ProvisionError::Unavailable(
                UnavailableCause::AuditNotRedacting
                | UnavailableCause::NotBootstrapped
                | UnavailableCause::LoginRefused
                | UnavailableCause::Forbidden
                | UnavailableCause::Vault,
            ) => Self::Unavailable { reason: "openbao" },
        }
    }
}

async fn provision<Vaults, Authorization>(
    State(state): State<VaultRouterState<Vaults, Authorization>>,
    _internal: MacroAuthorizationExtractor<Authorization, InternalOnly>,
    Path(team_id): Path<Uuid>,
    Json(request): Json<ProvisionRequest>,
) -> Response
where
    Vaults: TeamVaults,
    Authorization: MacroAuthorizationService,
{
    let budget = Duration::from_millis(request.deadline_ms);
    if budget.is_zero() || budget > MAX_BUDGET {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let response = match state.vaults.provision(TeamId(team_id), budget).await {
        Ok(provisioned) => VaultResponse::Ready {
            created: Some(provisioned.created_any()),
        },
        Err(error) => error.into(),
    };
    response.respond(true)
}

async fn inspect<Vaults, Authorization>(
    State(state): State<VaultRouterState<Vaults, Authorization>>,
    _internal: MacroAuthorizationExtractor<Authorization, InternalOnly>,
    Path(team_id): Path<Uuid>,
) -> Response
where
    Vaults: TeamVaults,
    Authorization: MacroAuthorizationService,
{
    let response = match state.vaults.inspect(TeamId(team_id)).await {
        Ok(Readiness::Absent) => VaultResponse::Absent,
        Ok(Readiness::Partial) => VaultResponse::Partial,
        Ok(Readiness::Ready) => VaultResponse::Ready { created: None },
        Ok(Readiness::Incompatible(piece)) => VaultResponse::Incompatible {
            piece: piece.as_str(),
        },
        Err(error) => error.into(),
    };
    response.respond(false)
}

#[cfg(test)]
mod test;
