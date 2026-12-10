//! The layer that refuses a permission-gated run's request on a document
//! made through a handle of another class ([`agent_permissions_core::handle`]).
//!
//! It acts only when every one of these holds, cheapest first: the request
//! names an SDK handle ([`SDK_RECEIVER_HEADER`]) of the document family, its
//! path is a document's (`/{document_id}…` under `/documents`) with the
//! handle's own id, and its credential signs `permission_gated`. Anything
//! else passes untouched, so people, ungated programs and requests about
//! another entity never pay for a lookup.

#[cfg(test)]
mod test;

use axum::extract::{Request, State};
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use macro_authorization_core::ports::MacroAuthorizationService;
use macro_authorization_inbound::{
    MacroAuthorizationState, SdkReceiver, request_is_permission_gated,
};

#[cfg(doc)]
use macro_authorization_inbound::SDK_RECEIVER_HEADER;

use agent_permissions_core::handle::{
    DocumentClass, DocumentKinds, HANDLE_TYPE_POLICY, HandleTypePolicy, check_handle,
};

/// What the layer needs: the credential check and the document lookup.
#[derive(Clone)]
pub struct HandleCheckState<Svc, Kinds> {
    authorization: MacroAuthorizationState<Svc>,
    kinds: Kinds,
    policy: HandleTypePolicy,
}

impl<Svc, Kinds> HandleCheckState<Svc, Kinds> {
    /// Check with `authorization`'s credentials and `kinds`' documents,
    /// under [`HANDLE_TYPE_POLICY`].
    pub fn new(authorization: MacroAuthorizationState<Svc>, kinds: Kinds) -> Self {
        Self {
            authorization,
            kinds,
            policy: HANDLE_TYPE_POLICY,
        }
    }

    /// Check under `policy` instead.
    pub fn with_policy(mut self, policy: HandleTypePolicy) -> Self {
        self.policy = policy;
        self
    }
}

/// The document id a path under `/documents` names: its first segment,
/// with or without the `/documents` prefix the router may have stripped.
fn document_id(path: &str) -> Option<&str> {
    use nom::Parser as _;
    use nom::bytes::complete::{tag, take_while1};
    use nom::combinator::opt;
    let (_, (_, _, id)) = (
        opt(tag::<_, _, ()>("/documents")),
        tag("/"),
        take_while1(|c: char| c != '/'),
    )
        .parse(path)
        .ok()?;
    Some(id)
}

/// The middleware: mount with `axum::middleware::from_fn_with_state` on the
/// `/documents` routes.
pub async fn refuse_mismatched_handles<Svc, Kinds>(
    State(state): State<HandleCheckState<Svc, Kinds>>,
    request: Request,
    next: Next,
) -> Response
where
    Svc: MacroAuthorizationService,
    Kinds: DocumentKinds,
{
    let Some(receiver) = SdkReceiver::of(&request) else {
        return next.run(request).await;
    };
    if state.policy == HandleTypePolicy::Allow
        || receiver.class.parse::<DocumentClass>().is_err()
        || document_id(request.uri().path()) != Some(receiver.id.as_str())
    {
        return next.run(request).await;
    }
    let (request, gated) = request_is_permission_gated(request, &state.authorization).await;
    if !gated {
        return next.run(request).await;
    }
    match check_handle(&state.kinds, state.policy, &receiver.class, &receiver.id).await {
        Ok(Ok(())) => next.run(request).await,
        Ok(Err(mismatch)) => {
            tracing::warn!(
                document_id = %receiver.id,
                handle = %mismatch.handle,
                real = %mismatch.real,
                "refused a gated program's handle whose class isn't its document's type"
            );
            (
                StatusCode::FORBIDDEN,
                axum::Json(serde_json::json!({ "message": mismatch.message() })),
            )
                .into_response()
        }
        // Fail closed: the gate's decision depends on this check.
        Err(error) => {
            tracing::error!(error = ?error, document_id = %receiver.id, "could not read a document's type");
            (
                StatusCode::SERVICE_UNAVAILABLE,
                axum::Json(serde_json::json!({
                    "message": "Couldn't check what this document is. Try again shortly."
                })),
            )
                .into_response()
        }
    }
}
