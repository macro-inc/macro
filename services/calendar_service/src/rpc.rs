//! The internal API other services call over mTLS gRPC (`calendar_service_rpc`),
//! mounted on port 8451 beside the HTTP API.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use calendar_events_core::ports::{
    CalendarEventDetailsReader, CalendarMutationService, MeetingLinkProvider,
};
use calendar_scheduling_core::administration::SchedulingAdministration;
use calendar_service_rpc::{ErrorCode, ErrorResponse};
use macro_env::Environment;
use macro_rpc::tls::InternalRpcCredentials;
use service_urls::CalendarServiceRpcUrl;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

pub mod mutations;
pub mod scheduling;

use mutations::CalendarMutationsRpc;
use scheduling::SchedulingAdministrationRpc;

/// How long internal calls in flight may run on at shutdown. Together with
/// `EVENT_BROKER_DRAIN_TIMEOUT` (10 s) in `main.rs`, this fits comfortably
/// inside ECS's 40 s `INTERNAL_RPC_STOP_TIMEOUT_SECONDS`.
pub const INTERNAL_RPC_DRAIN_TIMEOUT: Duration = Duration::from_secs(25);
/// How long a caller's connection lives before the server asks it to
/// reconnect. Callers reach this service through a layer-4 NLB, which balances
/// connections rather than calls: ageing re-spreads callers across tasks and
/// makes them present re-issued certificates.
const INTERNAL_RPC_MAX_CONNECTION_AGE: Duration = Duration::from_secs(30 * 60);
/// How long calls in flight may run once a connection is aged or draining.
const INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE: Duration = INTERNAL_RPC_DRAIN_TIMEOUT;

const _: () = assert!(INTERNAL_RPC_DRAIN_TIMEOUT.as_secs() + 10 <= 35);

/// Error returned by every RPC when `calendar_sync_enabled` is off, matching
/// the HTTP router's kill switch behavior with an explicit non-retryable
/// `FAILED_PRECONDITION` status.
pub(crate) fn sync_disabled_error() -> ErrorResponse {
    ErrorResponse::new(ErrorCode::CalendarSyncDisabled, "calendar sync is disabled")
}

/// The port the internal gRPC API listens on: its typed address's. Locally
/// that honours `OVERRIDE_CALENDAR_SERVICE_RPC_URL`, so parallel end-to-end
/// stacks each listen on their own (`:0` picks a free one).
pub fn listen_port(environment: Environment) -> anyhow::Result<u16> {
    let url = if matches!(environment, Environment::Local) {
        CalendarServiceRpcUrl::new_for_environment(environment)?
    } else {
        CalendarServiceRpcUrl::default_for_environment(environment)
    };
    url.parse_url()
        .context("the calendar service's RPC URL is invalid")?
        .port_or_known_default()
        .context("the calendar service's RPC URL names no port")
}

/// The internal gRPC API, served on its own port until [`Self::stop`].
pub struct InternalRpcServer {
    tasks: TaskTracker,
    detached_tasks: TaskTracker,
    stop: CancellationToken,
    /// Keeps the certificate expiry gauge reporting for the process's life.
    _certificate_expiry: macro_rpc::tls::CertificateExpiry,
}

impl InternalRpcServer {
    /// Serve `CalendarMutations` and `SchedulingAdministration` on `port` with
    /// mTLS under the internal CA. A certificate, key or CA bundle that does
    /// not parse, or a port already taken, fails startup.
    pub async fn start<M, L, S>(
        credentials: &InternalRpcCredentials,
        calendar_sync_enabled: bool,
        mutations: Arc<M>,
        meeting_links: Arc<L>,
        scheduling: Arc<S>,
        port: u16,
    ) -> anyhow::Result<Self>
    where
        M: CalendarMutationService + CalendarEventDetailsReader,
        L: MeetingLinkProvider,
        S: SchedulingAdministration,
    {
        let certificate_expiry =
            macro_rpc::tls::report_certificate_expiry(&credentials.certificate_pem)
                .context("INTERNAL_RPC_CERTIFICATE is not a readable certificate")?;
        let tls = macro_rpc::tls::server_config(
            &credentials.ca_bundle_pem,
            &credentials.certificate_pem,
            &credentials.private_key_pem,
        )
        .context("INTERNAL_RPC_CERTIFICATE, INTERNAL_RPC_PRIVATE_KEY and INTERNAL_RPC_CA_BUNDLE do not make a TLS configuration")?;
        let settings = macro_rpc::server::ServerSettings {
            max_connection_age: Some(INTERNAL_RPC_MAX_CONNECTION_AGE),
            max_connection_age_grace: INTERNAL_RPC_MAX_CONNECTION_AGE_GRACE,
            ..Default::default()
        };
        let detached_tasks = TaskTracker::new();
        let server = calendar_service_rpc::server::add_services(
            macro_rpc::server::ServerBuilder::new(settings),
            Arc::new(CalendarMutationsRpc::new(
                calendar_sync_enabled,
                mutations,
                meeting_links,
            )),
            Arc::new(SchedulingAdministrationRpc::new(
                calendar_sync_enabled,
                scheduling,
                detached_tasks.clone(),
            )),
        )
        .build()
        .await
        .context("failed to build the internal gRPC server")?;
        let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
            .await
            .with_context(|| format!("failed to bind the internal gRPC port {port}"))?;
        let port = listener.local_addr()?.port();
        tracing::info!(port, "internal gRPC API listening");

        let tasks = TaskTracker::new();
        let stop = CancellationToken::new();
        tasks.spawn(server.serve_tls(listener, Arc::new(tls), tasks.clone(), stop.clone()));
        tasks.close();
        Ok(Self {
            tasks,
            detached_tasks,
            stop,
            _certificate_expiry: certificate_expiry,
        })
    }

    /// Stop accepting, and wait (bounded) for the calls and detached booking
    /// tasks in flight.
    pub async fn stop(self) {
        self.stop.cancel();
        let deadline = tokio::time::Instant::now() + INTERNAL_RPC_DRAIN_TIMEOUT;
        if tokio::time::timeout_at(deadline, self.tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                timeout_seconds = INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
                "timed out waiting for internal gRPC calls to finish"
            );
        }
        self.detached_tasks.close();
        if tokio::time::timeout_at(deadline, self.detached_tasks.wait())
            .await
            .is_err()
        {
            tracing::warn!(
                timeout_seconds = INTERNAL_RPC_DRAIN_TIMEOUT.as_secs(),
                "timed out waiting for detached internal gRPC booking tasks to finish"
            );
        }
    }
}
