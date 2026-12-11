use ::axum::middleware::{FromExtractorLayer, from_extractor_with_state};

use macro_authorization_core::ports::MacroAuthorizationService;

use super::{InternalOnly, MacroAuthorizationExtractor, MacroAuthorizationState};

/// The layer [`require_internal`] returns.
pub type RequireInternalLayer<Svc> = FromExtractorLayer<
    MacroAuthorizationExtractor<Svc, InternalOnly>,
    MacroAuthorizationState<Svc>,
>;

/// Refuses every request to the routes it wraps unless an internal caller sent
/// it, before anything else on those routes runs.
///
/// Put it on the router that holds a service's internal-only routes with
/// [`Router::layer`](::axum::Router::layer), not `route_layer`, after every
/// other layer there, then nest that router. Don't merge it: a merged router's
/// 404 can become the whole service's, and this layer would then answer every
/// unknown path. It then runs before each route's own middleware (one that
/// loads the entity named in the path would otherwise answer differently for
/// ids that exist) and also answers a wrong method on a route. Handlers keep
/// their own extractor; this guard is the boundary, so a handler that forgets
/// one is not an open route.
///
/// It answers as [`MacroAuthorizationExtractor`] with [`InternalOnly`]: 401
/// without a valid internal key, 403 for a valid credential of another kind.
///
/// A path under the mount that names no route gets the outer router's 404,
/// outside this guard: axum answers a nested router's unknown paths from the
/// outer router. That answer is the same for every caller and id. Mounting the
/// router as a service would guard those paths too, but the request span would
/// then lose the matched route (`http.route`, and the redaction of `url.path`).
pub fn require_internal<Svc>(state: MacroAuthorizationState<Svc>) -> RequireInternalLayer<Svc>
where
    Svc: MacroAuthorizationService,
{
    from_extractor_with_state(state)
}
