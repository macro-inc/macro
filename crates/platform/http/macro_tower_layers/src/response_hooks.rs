//! Work an extractor registers for when the request's response is ready.
//!
//! An extractor knows who made a request but never sees its response; a
//! layer sees the response but not what the extractor learned. The layer puts
//! [`ResponseHooks`] in the request's extensions, extractors register closures
//! on it, and the layer runs them with the status once the inner service
//! answers, or with `None` if the request is dropped first (a client
//! disconnect cancels the handler). Hooks run on the request's task, so they
//! must be quick and never block: hand work to a channel, never await I/O.

#[cfg(test)]
mod test;

use std::{
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex, PoisonError},
    task::{Context, Poll},
};

use http::{Request, Response, StatusCode};
use tower::{Layer, Service};

type Hook = Box<dyn FnOnce(Option<StatusCode>) + Send>;

/// Closures to run with a request's response status, registered by key so a
/// request authenticated twice (two extractors) runs each hook once.
#[derive(Clone, Default)]
pub struct ResponseHooks(Arc<Mutex<Vec<(&'static str, Hook)>>>);

impl std::fmt::Debug for ResponseHooks {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ResponseHooks")
            .finish_non_exhaustive()
    }
}

impl ResponseHooks {
    /// Register `hook` under `key`, unless a hook is already registered under
    /// it. Returns whether `hook` was registered.
    pub fn register_once(
        &self,
        key: &'static str,
        hook: impl FnOnce(Option<StatusCode>) + Send + 'static,
    ) -> bool {
        let mut hooks = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if hooks.iter().any(|(registered, _)| *registered == key) {
            return false;
        }
        hooks.push((key, Box::new(hook)));
        true
    }

    fn run(&self, status: Option<StatusCode>) {
        let hooks = std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner));
        for (_, hook) in hooks {
            hook(status);
        }
    }
}

/// Runs the hooks with `None` if the response never arrives.
struct RunOnDrop(Option<ResponseHooks>);

impl RunOnDrop {
    fn finish(mut self, status: StatusCode) {
        if let Some(hooks) = self.0.take() {
            hooks.run(Some(status));
        }
    }
}

impl Drop for RunOnDrop {
    fn drop(&mut self) {
        if let Some(hooks) = self.0.take() {
            hooks.run(None);
        }
    }
}

/// Puts [`ResponseHooks`] on every request and runs them with its response.
#[derive(Clone, Copy, Debug, Default)]
pub struct ResponseHooksLayer;

impl<S> Layer<S> for ResponseHooksLayer {
    type Service = ResponseHooksService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        ResponseHooksService { inner }
    }
}

/// The service [`ResponseHooksLayer`] wraps around its inner service.
#[derive(Clone, Debug)]
pub struct ResponseHooksService<S> {
    inner: S,
}

impl<S, ReqBody, ResBody> Service<Request<ReqBody>> for ResponseHooksService<S>
where
    S: Service<Request<ReqBody>, Response = Response<ResBody>>,
    S::Future: Send + 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, mut request: Request<ReqBody>) -> Self::Future {
        let hooks = ResponseHooks::default();
        request.extensions_mut().insert(hooks.clone());
        let guard = RunOnDrop(Some(hooks));
        let response = self.inner.call(request);
        Box::pin(async move {
            let response = response.await?;
            guard.finish(response.status());
            Ok(response)
        })
    }
}
