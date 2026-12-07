//! The caller's trace continues in the host, across the wire. A binary of
//! its own: a thread-local subscriber is the only way to watch spans in a
//! test, and other tests creating the same spans at the same time on other
//! threads disable them for it (tracing caches each callsite's interest
//! process-wide).

use std::sync::{Arc, Mutex};
use std::time::Duration;

use firecracker_host_api::exec::ExecRequest;
use firecracker_host_api::{
    Action, Computer, ComputerId, CreateComputer, ErrorCode, ErrorResponse, GoldenImage, GoldenKey,
    GoldenUsage, HostInfo, HostLimits, NetworkSlots, ReplaceSystemDisk, SetEnrollment, StageImage,
    StagedImage,
};
use firecracker_host_rpc::client::HostRpcClient;
use firecracker_host_rpc::{ExecInputStream, ExecOutputStream, HostControl};
use hyper_util::rt::TokioIo;
use macro_rpc::server::{ServerBuilder, ServerSettings};
use opentelemetry::trace::{TraceContextExt as _, TracerProvider as _};
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;
use tracing_opentelemetry::OpenTelemetrySpanExt as _;
use tracing_subscriber::layer::SubscriberExt as _;

/// Answers `host` with the trace id it ran in; nothing else.
#[derive(Default)]
struct TracedHost {
    traces: Mutex<Vec<Option<String>>>,
}

fn not_here() -> ErrorResponse {
    ErrorResponse {
        code: ErrorCode::Internal,
        message: "not in this test".to_owned(),
    }
}

impl HostControl for TracedHost {
    type Error = ErrorResponse;

    async fn host(&self) -> Result<HostInfo, ErrorResponse> {
        self.traces
            .lock()
            .unwrap()
            .push(macro_tower_layers::current_trace_id());
        Ok(HostInfo {
            name: "traced".to_owned(),
            firecracker_version: "v1.18.0".to_owned(),
            agent_version: None,
            limits: None,
            cpus: 1,
            memory_total_bytes: 1,
            memory_available_bytes: 1,
            guest_resident_memory_bytes: 0,
            ksm_shared_bytes: 0,
            network_slots: NetworkSlots { total: 1, free: 1 },
            images: vec![],
            goldens: vec![],
            move_address: None,
        })
    }

    async fn set_host_limits(&self, _limits: HostLimits) -> Result<(), ErrorResponse> {
        Err(not_here())
    }

    async fn goldens(&self) -> Result<Vec<GoldenImage>, ErrorResponse> {
        Err(not_here())
    }

    async fn build_golden(&self, _key: GoldenKey) -> Result<GoldenImage, ErrorResponse> {
        Err(not_here())
    }

    async fn golden_usage(&self) -> Result<Vec<GoldenUsage>, ErrorResponse> {
        Err(not_here())
    }

    async fn delete_golden(&self, _key: GoldenKey) -> Result<(), ErrorResponse> {
        Err(not_here())
    }

    async fn images(&self) -> Result<Vec<StagedImage>, ErrorResponse> {
        Err(not_here())
    }

    async fn stage_image(&self, _request: StageImage) -> Result<StagedImage, ErrorResponse> {
        Err(not_here())
    }

    async fn computers(&self) -> Result<Vec<Computer>, ErrorResponse> {
        Err(not_here())
    }

    async fn computer(&self, _computer_id: ComputerId) -> Result<Computer, ErrorResponse> {
        Err(not_here())
    }

    async fn create(
        &self,
        _computer_id: ComputerId,
        _request: CreateComputer,
    ) -> Result<Computer, ErrorResponse> {
        Err(not_here())
    }

    async fn destroy(&self, _computer_id: ComputerId) -> Result<(), ErrorResponse> {
        Err(not_here())
    }

    async fn set_enrollment(
        &self,
        _computer_id: ComputerId,
        _request: SetEnrollment,
    ) -> Result<Computer, ErrorResponse> {
        Err(not_here())
    }

    async fn clear_enrollment(&self, _computer_id: ComputerId) -> Result<(), ErrorResponse> {
        Err(not_here())
    }

    async fn power(
        &self,
        _computer_id: ComputerId,
        _action: Action,
    ) -> Result<Computer, ErrorResponse> {
        Err(not_here())
    }

    async fn replace_system_disk(
        &self,
        _computer_id: ComputerId,
        _request: ReplaceSystemDisk,
    ) -> Result<Computer, ErrorResponse> {
        Err(not_here())
    }

    async fn exec(
        &self,
        _computer_id: ComputerId,
        _request: ExecRequest,
        _input: ExecInputStream,
        _deadline: Option<Instant>,
    ) -> Result<ExecOutputStream<ErrorResponse>, ErrorResponse> {
        Err(not_here())
    }
}

#[tokio::test]
async fn the_callers_trace_continues_in_the_host() {
    opentelemetry::global::set_text_map_propagator(
        opentelemetry_sdk::propagation::TraceContextPropagator::new(),
    );
    let provider = opentelemetry_sdk::trace::SdkTracerProvider::builder().build();
    let subscriber = tracing_subscriber::registry()
        .with(tracing_opentelemetry::layer().with_tracer(provider.tracer("test")));
    // One thread runs the test, the server and the client: the default
    // subscriber covers all three.
    let _subscriber = tracing::subscriber::set_default(subscriber);

    let host = Arc::new(TracedHost::default());
    let server = firecracker_host_rpc::server::add_control(
        ServerBuilder::new(ServerSettings::default()),
        Arc::clone(&host),
    )
    .build()
    .await
    .unwrap();
    let (client_io, server_io) = tokio::io::duplex(64 * 1024);
    let tasks = TaskTracker::new();
    tasks.spawn({
        let tasks = tasks.clone();
        async move {
            server
                .serve_connection(server_io, tasks, CancellationToken::new())
                .await
        }
    });
    let mut client_io = Some(client_io);
    let channel = tonic::transport::Endpoint::from_static("http://in-process")
        .connect_with_connector(tower::service_fn(move |_| {
            let io = client_io.take();
            async move {
                io.map(TokioIo::new)
                    .ok_or(std::io::Error::other("one connection"))
            }
        }))
        .await
        .unwrap();
    let client = HostRpcClient::over_channel(channel, Duration::from_secs(5));
    let caller = tracing::info_span!("caller");
    let trace_id = caller
        .context()
        .span()
        .span_context()
        .trace_id()
        .to_string();

    tracing::Instrument::instrument(client.host(), caller)
        .await
        .unwrap();

    assert_eq!(*host.traces.lock().unwrap(), vec![Some(trace_id)]);
}
