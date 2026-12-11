use super::connection_drop_prevention_handler;
use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
    routing::post,
};
use std::sync::{Arc, Mutex};
use tower::ServiceExt;
use tracing::{Instrument, Subscriber};
use tracing_subscriber::{Layer, layer::Context, layer::SubscriberExt, registry::LookupSpan};

const PANIC_MESSAGE: &str = "handler panicked";

fn router() -> Router {
    Router::new()
        .route("/ok", post(|| async { StatusCode::CREATED }))
        .route(
            "/panics",
            post(|| async {
                if PANIC_MESSAGE.is_empty() {
                    return StatusCode::OK;
                }
                std::panic::panic_any(PANIC_MESSAGE)
            }),
        )
        .route(
            "/span",
            post(|| async {
                tracing::info_span!("handler").in_scope(|| {});
                StatusCode::OK
            }),
        )
        .layer(axum::middleware::from_fn(
            connection_drop_prevention_handler,
        ))
}

fn post_to(path: &str) -> Request<Body> {
    Request::post(path).body(Body::empty()).unwrap()
}

#[tokio::test]
async fn a_mutation_answers_from_its_own_task() {
    let response = router().oneshot(post_to("/ok")).await.unwrap();
    assert_eq!(response.status(), StatusCode::CREATED);
}

#[tokio::test]
async fn a_handler_panic_unwinds_with_its_own_payload() {
    let request = tokio::spawn(router().oneshot(post_to("/panics")));
    let error = request.await.expect_err("the request unwinds");
    assert!(error.is_panic());
    let payload = error.into_panic();
    assert_eq!(payload.downcast_ref::<&str>(), Some(&PANIC_MESSAGE));
}

/// A span's name and its parent's name.
type SpanParent = (String, Option<String>);

/// Records each new span's name with its parent's name.
#[derive(Clone, Default)]
struct Parents(Arc<Mutex<Vec<SpanParent>>>);

impl<S: Subscriber + for<'a> LookupSpan<'a>> Layer<S> for Parents {
    fn on_new_span(
        &self,
        _attrs: &tracing::span::Attributes<'_>,
        id: &tracing::span::Id,
        ctx: Context<'_, S>,
    ) {
        if let Some(span) = ctx.span(id) {
            let parent = span.parent().map(|parent| parent.name().to_owned());
            self.0
                .lock()
                .unwrap()
                .push((span.name().to_owned(), parent));
        }
    }
}

#[tokio::test]
async fn the_task_runs_inside_the_request_span() {
    let parents = Parents::default();
    let subscriber = tracing_subscriber::registry().with(parents.clone());
    let _guard = tracing::subscriber::set_default(subscriber);

    let response = router()
        .oneshot(post_to("/span"))
        .instrument(tracing::info_span!("request"))
        .await
        .unwrap();

    assert_eq!(response.status(), StatusCode::OK);
    let recorded = parents.0.lock().unwrap().clone();
    assert!(
        recorded.contains(&("handler".to_owned(), Some("request".to_owned()))),
        "{recorded:?}"
    );
}
