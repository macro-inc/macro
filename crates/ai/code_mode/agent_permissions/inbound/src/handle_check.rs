//! The layer that refuses a permission-gated run's request on a document
//! made through a handle of another class ([`agent_permissions_core::handle`]).
//!
//! It acts on a route naming a document (a `{document_id}` path parameter)
//! whose credential signs `permission_gated`, under
//! [`HandleTypePolicy::RefuseMismatch`]. Such a request must name the
//! document-family SDK handle it was made through ([`SDK_RECEIVER_HEADER`]),
//! with the path's document id: the gated run's runtime always sends it, so
//! a request without it, with another class, or with another id did not
//! come through a handle and is refused. Anything else passes untouched:
//! people, ungated programs and routes naming no document never pay for a
//! lookup.

#[cfg(test)]
mod test;

use axum::extract::rejection::RawPathParamsRejection;
use axum::extract::{RawPathParams, Request, State};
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

/// The refusal for a gated request on a document that names no handle of
/// the document family with the path's id.
const NO_HANDLE_REFUSAL: &str = "A permission-gated program reaches a document only through its handle: call the method on macro.documents.byId(id), macro.tasks.byId(id) or the document's other handle, so the permissions for its methods apply.";

/// The document id the matched route names, if it has a `document_id`
/// parameter.
fn path_document_id(params: &RawPathParams) -> Option<&str> {
    params
        .iter()
        .find_map(|(name, value)| (name == DOCUMENT_ID_PARAM).then_some(value))
}

/// The path parameter a route naming a document uses.
const DOCUMENT_ID_PARAM: &str = "document_id";

fn refuse(message: impl Into<String>) -> Response {
    (
        StatusCode::FORBIDDEN,
        axum::Json(serde_json::json!({ "message": message.into() })),
    )
        .into_response()
}

/// The middleware: mount with `axum::middleware::from_fn_with_state` on the
/// `/documents` routes (with `Router::layer`, so it runs after routing and
/// sees the route's parameters).
pub async fn refuse_mismatched_handles<Svc, Kinds>(
    State(state): State<HandleCheckState<Svc, Kinds>>,
    params: Result<RawPathParams, RawPathParamsRejection>,
    request: Request,
    next: Next,
) -> Response
where
    Svc: MacroAuthorizationService,
    Kinds: DocumentKinds,
{
    if state.policy == HandleTypePolicy::Allow {
        return next.run(request).await;
    }
    // `None` when the route's parameters aren't text: whatever they name, a
    // gated request can't show it went through that document's handle.
    let document_id = match &params {
        Ok(params) => match path_document_id(params) {
            Some(document_id) => Some(document_id),
            None => return next.run(request).await,
        },
        Err(RawPathParamsRejection::InvalidUtf8InPathParam(_)) => None,
        Err(_) => return next.run(request).await,
    };
    let (request, gated) = request_is_permission_gated(request, &state.authorization).await;
    if !gated {
        return next.run(request).await;
    }
    let receiver = SdkReceiver::of(&request);
    let Some(receiver) = receiver.filter(|receiver| {
        document_id == Some(receiver.id.as_str())
            && DocumentClass::of_handle(&receiver.class).is_some()
    }) else {
        tracing::warn!(
            ?document_id,
            "refused a gated program's request on a document that names no handle of it"
        );
        return refuse(NO_HANDLE_REFUSAL);
    };
    match check_handle(&state.kinds, state.policy, &receiver.class, &receiver.id).await {
        Ok(Ok(())) => next.run(request).await,
        Ok(Err(mismatch)) => {
            tracing::warn!(
                document_id = %receiver.id,
                handle = %mismatch.handle,
                real = %mismatch.real,
                "refused a gated program's handle whose class isn't its document's type"
            );
            refuse(mismatch.message())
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
