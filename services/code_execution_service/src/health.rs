//! `GET /health`: 503 until the startup self-test passes, then 200 with
//! what the host holds, unless the host can no longer start sandboxes
//! ([`serving`]): then 503 again, so the load balancer stops sending it
//! runs. The NLB's target health check and the local stack's compose
//! healthcheck read it.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use code_execution_sandbox::launcher::BwrapLauncher;
use serde::Serialize;

/// Fewer free uid slots than this means slots leaked: at the most a host
/// legitimately holds (32 runs, 4 checks, the warm pool and its refills),
/// more than this many are free.
pub const MIN_FREE_UID_SLOTS: usize = 4;
/// Sandbox boots failing this many times in a row means the host can't
/// start sandboxes any more.
pub const MAX_BOOT_FAILURES: usize = 5;

/// Whether a ready host still takes runs: enough free uid slots, and boots
/// working.
pub fn serving(free_uid_slots: usize, boot_failures: usize) -> bool {
    free_uid_slots >= MIN_FREE_UID_SLOTS && boot_failures < MAX_BOOT_FAILURES
}

/// Readiness and the launcher it reports on.
pub struct Health {
    ready: AtomicBool,
    launcher: BwrapLauncher,
}

#[derive(Serialize)]
struct Body {
    status: &'static str,
    /// Sandboxes taken for runs and checks and not yet torn down.
    live_sandboxes: usize,
    /// Pre-booted sandboxes waiting, per profile.
    warm: std::collections::BTreeMap<String, usize>,
    /// The Landlock ABI sandboxes run under (0: none).
    landlock_abi: Option<u8>,
    /// uid slots free for new sandboxes.
    free_uid_slots: usize,
    /// Sandbox boots that failed in a row.
    boot_failures: usize,
}

impl Health {
    /// Not ready yet.
    pub fn new(launcher: BwrapLauncher) -> Arc<Self> {
        Arc::new(Self {
            ready: AtomicBool::new(false),
            launcher,
        })
    }

    /// The self-test passed.
    pub fn set_ready(&self) {
        self.ready.store(true, Ordering::Release);
    }

    /// The `/health` router.
    pub fn router(self: &Arc<Self>) -> axum::Router {
        axum::Router::new()
            .route("/health", axum::routing::get(health))
            .with_state(Arc::clone(self))
    }
}

async fn health(State(health): State<Arc<Health>>) -> Response {
    let started = health.ready.load(Ordering::Acquire);
    let free_uid_slots = health.launcher.free_uid_slots();
    let boot_failures = health.launcher.consecutive_boot_failures();
    let degraded = started && !serving(free_uid_slots, boot_failures);
    if degraded {
        tracing::error!(
            free_uid_slots,
            boot_failures,
            "the host can't start sandboxes; reporting unhealthy"
        );
    }
    let ready = started && !degraded;
    let body = Body {
        status: if ready {
            "ok"
        } else if degraded {
            "degraded"
        } else {
            "starting"
        },
        free_uid_slots,
        boot_failures,
        live_sandboxes: health.launcher.live_sandboxes(),
        warm: health
            .launcher
            .warm()
            .into_iter()
            .map(|(profile, count)| (format!("{profile:?}"), count))
            .collect(),
        landlock_abi: health.launcher.landlock_abi(),
    };
    let status = if ready {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, axum::Json(body)).into_response()
}

#[cfg(test)]
mod test;
