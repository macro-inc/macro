use std::{
    convert::Infallible,
    sync::{Arc, Mutex},
};

use http::{Request, Response, StatusCode};
use tower::{ServiceBuilder, ServiceExt, service_fn};

use super::*;

type Seen = Arc<Mutex<Vec<Option<StatusCode>>>>;

/// A handler that registers the same hook twice, like a route with two
/// authenticating extractors, then answers `status`.
async fn handler(
    request: Request<()>,
    seen: Seen,
    status: StatusCode,
) -> Result<Response<()>, Infallible> {
    let hooks = request.extensions().get::<ResponseHooks>().unwrap().clone();
    for _ in 0..2 {
        let seen = seen.clone();
        hooks.register_once("test", move |status| seen.lock().unwrap().push(status));
    }
    let mut response = Response::new(());
    *response.status_mut() = status;
    Ok(response)
}

#[tokio::test]
async fn a_registered_hook_runs_once_with_the_response_status() {
    let seen = Seen::default();
    let service = ServiceBuilder::new()
        .layer(ResponseHooksLayer)
        .service(service_fn({
            let seen = seen.clone();
            move |request| handler(request, seen.clone(), StatusCode::CREATED)
        }));

    let response = service.oneshot(Request::new(())).await.unwrap();

    assert_eq!(response.status(), StatusCode::CREATED);
    assert_eq!(*seen.lock().unwrap(), [Some(StatusCode::CREATED)]);
}

#[tokio::test]
async fn a_dropped_request_runs_its_hooks_without_a_status() {
    let seen = Seen::default();
    let service = ServiceBuilder::new()
        .layer(ResponseHooksLayer)
        .service(service_fn({
            let seen = seen.clone();
            move |request: Request<()>| {
                let seen = seen.clone();
                async move {
                    let hooks = request.extensions().get::<ResponseHooks>().unwrap().clone();
                    hooks.register_once("test", move |status| seen.lock().unwrap().push(status));
                    std::future::pending::<Result<Response<()>, Infallible>>().await
                }
            }
        }));

    let mut call = Box::pin(service.oneshot(Request::new(())));
    assert!(futures_poll_once(call.as_mut()).await.is_none());
    drop(call);

    assert_eq!(*seen.lock().unwrap(), [None]);
}

/// Polls `future` once, returning its output if it finished.
async fn futures_poll_once<F: Future + Unpin>(mut future: F) -> Option<F::Output> {
    std::future::poll_fn(|cx| match std::pin::Pin::new(&mut future).poll(cx) {
        std::task::Poll::Ready(output) => std::task::Poll::Ready(Some(output)),
        std::task::Poll::Pending => std::task::Poll::Ready(None),
    })
    .await
}
