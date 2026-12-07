//! The gRPC client: [`HostRpcClient`] implements [`HostControl`] and
//! [`HostMoves`] over the agent's gRPC listener.
//!
//! Every call carries a deadline (the client's timeout, or the one given to
//! an exec), zstd compression, the caller's trace context and a
//! `rpc.client` span (`macro_rpc::client`). A unary request whose repeat
//! does the work at most once (all but a restart) is retried while the
//! agent cannot be reached; a restart and an exec are sent once.

use std::time::Duration;

use firecracker_host_api::exec::ExecRequest;
use firecracker_host_api::moves::{AdoptComputer, ExpectMove, MoveHolding, Replicate, Replication};
use firecracker_host_api::{
    Action, Computer, ComputerId, CreateComputer, GoldenImage, GoldenKey, GoldenUsage, HostInfo,
    HostLimits, ReplaceSystemDisk, SetEnrollment, StageImage, StagedImage,
};
use futures::StreamExt;
use futures::stream::BoxStream;
use macro_rpc::client::{
    ConnectError, Endpoint, Idempotency, Method, TracedChannel, bidirectional, traced, unary,
};
use macro_rpc::convert::{ConversionError, required};
use tokio::time::Instant;
use tonic::transport::Channel;
use tonic_health::pb::health_check_response::ServingStatus;
use tonic_health::pb::health_client::HealthClient;

use crate::convert;
use crate::errors::HostRpcError;
use crate::generated as proto;
use crate::generated::host_control_client::HostControlClient;
use crate::generated::host_moves_client::HostMovesClient;
use crate::server::MAX_MESSAGE_BYTES;
use crate::service::{ExecInputStream, ExecOutput, ExecOutputStream, HostControl, HostMoves};

type StartedExec = std::pin::Pin<
    Box<
        dyn std::future::Future<
                Output = Result<
                    tonic::Response<tonic::Streaming<proto::ExecResponse>>,
                    tonic::Status,
                >,
            > + Send,
    >,
>;

/// The generated exec call, boxed in a generic function of its own:
/// written inline in the trait method, rustc fails to prove its future
/// `Send` (a higher-ranked lifetime error).
fn start_exec<Outgoing>(
    mut client: HostControlClient<TracedChannel>,
    request: tonic::Request<Outgoing>,
) -> StartedExec
where
    Outgoing: futures::Stream<Item = proto::ExecRequest> + Send + Sync + 'static,
{
    Box::pin(async move { client.exec(request).await })
}

const CONTROL: &str = proto::host_control_server::SERVICE_NAME;
const MOVES: &str = proto::host_moves_server::SERVICE_NAME;

fn control(method: &'static str) -> Method {
    Method {
        service: CONTROL,
        method,
    }
}

fn moves(method: &'static str) -> Method {
    Method {
        service: MOVES,
        method,
    }
}

/// The host API over gRPC.
#[derive(Debug, Clone)]
pub struct HostRpcClient {
    control: HostControlClient<TracedChannel>,
    moves: HostMovesClient<TracedChannel>,
    health: HealthClient<TracedChannel>,
    timeout: Duration,
}

impl HostRpcClient {
    /// A client for `endpoint` whose calls take at most `timeout` (an
    /// exec's start, without its own deadline). Makes no request: it
    /// connects on the first call and reconnects as needed.
    pub fn new(endpoint: &Endpoint, timeout: Duration) -> Result<Self, ConnectError> {
        Ok(Self::over_channel(
            macro_rpc::client::channel(endpoint)?,
            timeout,
        ))
    }

    /// A client over an already built `channel` (tests use an in-memory
    /// one).
    pub fn over_channel(channel: Channel, timeout: Duration) -> Self {
        let channel = traced(channel);
        let mut control = HostControlClient::new(channel.clone())
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        let health = HealthClient::new(channel.clone());
        let mut moves = HostMovesClient::new(channel)
            .max_decoding_message_size(MAX_MESSAGE_BYTES)
            .max_encoding_message_size(MAX_MESSAGE_BYTES)
            .send_compressed(macro_rpc::COMPRESSION[0]);
        for encoding in macro_rpc::COMPRESSION {
            control = control.accept_compressed(encoding);
            moves = moves.accept_compressed(encoding);
        }
        Self {
            control,
            moves,
            health,
            timeout,
        }
    }

    /// Whether the host can take computers now: `grpc.health.v1`'s answer
    /// for `HostControl`, which the agent keeps in step with its health
    /// checks.
    pub async fn ready(&self) -> Result<bool, HostRpcError> {
        let answer = unary(
            Method {
                service: "grpc.health.v1.Health",
                method: "Check",
            },
            Idempotency::Idempotent,
            self.timeout,
            tonic_health::pb::HealthCheckRequest {
                service: CONTROL.to_owned(),
            },
            |request| {
                let mut client = self.health.clone();
                async move { client.check(request).await }
            },
        )
        .await?;
        Ok(answer.status == ServingStatus::Serving as i32)
    }

    /// The same client with another timeout for each call.
    pub fn with_timeout(&self, timeout: Duration) -> Self {
        Self {
            timeout,
            ..self.clone()
        }
    }
}

fn computer(computer: Option<proto::Computer>) -> Result<Computer, HostRpcError> {
    Ok(convert::answered_computer(computer)?)
}

fn holding(holding: Option<proto::MoveHolding>) -> Result<MoveHolding, HostRpcError> {
    Ok(convert::answered_holding(holding)?)
}

fn replication(replication: Option<proto::Replication>) -> Result<Replication, HostRpcError> {
    Ok(convert::answered_replication(replication)?)
}

fn all<Proto, Domain>(messages: Vec<Proto>) -> Result<Vec<Domain>, HostRpcError>
where
    Domain: TryFrom<Proto, Error = ConversionError>,
{
    Ok(messages
        .into_iter()
        .map(Domain::try_from)
        .collect::<Result<_, _>>()?)
}

impl HostControl for HostRpcClient {
    type Error = HostRpcError;

    async fn host(&self) -> Result<HostInfo, HostRpcError> {
        let answer = unary(
            control("GetHost"),
            Idempotency::Idempotent,
            self.timeout,
            proto::GetHostRequest {},
            |request| {
                let mut client = self.control.clone();
                async move { client.get_host(request).await }
            },
        )
        .await?;
        Ok(required(answer.host, "host")?.try_into()?)
    }

    async fn set_host_limits(&self, limits: HostLimits) -> Result<(), HostRpcError> {
        unary(
            control("SetHostLimits"),
            Idempotency::Idempotent,
            self.timeout,
            proto::SetHostLimitsRequest {
                limits: Some(limits.into()),
            },
            |request| {
                let mut client = self.control.clone();
                async move { client.set_host_limits(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn goldens(&self) -> Result<Vec<GoldenImage>, HostRpcError> {
        let answer = unary(
            control("ListGoldens"),
            Idempotency::Idempotent,
            self.timeout,
            proto::ListGoldensRequest {},
            |request| {
                let mut client = self.control.clone();
                async move { client.list_goldens(request).await }
            },
        )
        .await?;
        all(answer.goldens)
    }

    async fn build_golden(&self, key: GoldenKey) -> Result<GoldenImage, HostRpcError> {
        let answer = unary(
            control("BuildGolden"),
            Idempotency::Idempotent,
            self.timeout,
            proto::BuildGoldenRequest {
                key: Some(key.into()),
            },
            |request| {
                let mut client = self.control.clone();
                async move { client.build_golden(request).await }
            },
        )
        .await?;
        Ok(required(answer.golden, "golden")?.try_into()?)
    }

    async fn golden_usage(&self) -> Result<Vec<GoldenUsage>, HostRpcError> {
        let answer = unary(
            control("ListGoldenUsage"),
            Idempotency::Idempotent,
            self.timeout,
            proto::ListGoldenUsageRequest {},
            |request| {
                let mut client = self.control.clone();
                async move { client.list_golden_usage(request).await }
            },
        )
        .await?;
        all(answer.goldens)
    }

    async fn delete_golden(&self, key: GoldenKey) -> Result<(), HostRpcError> {
        unary(
            control("DeleteGolden"),
            Idempotency::Idempotent,
            self.timeout,
            proto::DeleteGoldenRequest {
                key: Some(key.into()),
            },
            |request| {
                let mut client = self.control.clone();
                async move { client.delete_golden(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn images(&self) -> Result<Vec<StagedImage>, HostRpcError> {
        let answer = unary(
            control("ListImages"),
            Idempotency::Idempotent,
            self.timeout,
            proto::ListImagesRequest {},
            |request| {
                let mut client = self.control.clone();
                async move { client.list_images(request).await }
            },
        )
        .await?;
        all(answer.images)
    }

    async fn stage_image(&self, request: StageImage) -> Result<StagedImage, HostRpcError> {
        let answer = unary(
            control("StageImage"),
            Idempotency::Idempotent,
            self.timeout,
            proto::StageImageRequest::from(request),
            |request| {
                let mut client = self.control.clone();
                async move { client.stage_image(request).await }
            },
        )
        .await?;
        Ok(required(answer.image, "image")?.try_into()?)
    }

    async fn computers(&self) -> Result<Vec<Computer>, HostRpcError> {
        let answer = unary(
            control("ListComputers"),
            Idempotency::Idempotent,
            self.timeout,
            proto::ListComputersRequest {},
            |request| {
                let mut client = self.control.clone();
                async move { client.list_computers(request).await }
            },
        )
        .await?;
        all(answer.computers)
    }

    async fn computer(&self, computer_id: ComputerId) -> Result<Computer, HostRpcError> {
        let answer = unary(
            control("GetComputer"),
            Idempotency::Idempotent,
            self.timeout,
            proto::GetComputerRequest {
                computer_id: computer_id.to_string(),
            },
            |request| {
                let mut client = self.control.clone();
                async move { client.get_computer(request).await }
            },
        )
        .await?;
        computer(answer.computer)
    }

    async fn create(
        &self,
        computer_id: ComputerId,
        request: CreateComputer,
    ) -> Result<Computer, HostRpcError> {
        let answer = unary(
            control("CreateComputer"),
            Idempotency::Idempotent,
            self.timeout,
            convert::create_computer_request(computer_id, request),
            |request| {
                let mut client = self.control.clone();
                async move { client.create_computer(request).await }
            },
        )
        .await?;
        computer(answer.computer)
    }

    async fn destroy(&self, computer_id: ComputerId) -> Result<(), HostRpcError> {
        unary(
            control("DestroyComputer"),
            Idempotency::Idempotent,
            self.timeout,
            proto::DestroyComputerRequest {
                computer_id: computer_id.to_string(),
            },
            |request| {
                let mut client = self.control.clone();
                async move { client.destroy_computer(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn set_enrollment(
        &self,
        computer_id: ComputerId,
        request: SetEnrollment,
    ) -> Result<Computer, HostRpcError> {
        let answer = unary(
            control("SetEnrollment"),
            Idempotency::Idempotent,
            self.timeout,
            convert::set_enrollment_request(computer_id, request),
            |request| {
                let mut client = self.control.clone();
                async move { client.set_enrollment(request).await }
            },
        )
        .await?;
        computer(answer.computer)
    }

    async fn clear_enrollment(&self, computer_id: ComputerId) -> Result<(), HostRpcError> {
        unary(
            control("ClearEnrollment"),
            Idempotency::Idempotent,
            self.timeout,
            proto::ClearEnrollmentRequest {
                computer_id: computer_id.to_string(),
            },
            |request| {
                let mut client = self.control.clone();
                async move { client.clear_enrollment(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn power(
        &self,
        computer_id: ComputerId,
        action: Action,
    ) -> Result<Computer, HostRpcError> {
        // A repeated restart restarts again.
        let idempotency = match action {
            Action::Restart => Idempotency::Once,
            Action::Start
            | Action::Stop
            | Action::Freeze
            | Action::Unfreeze
            | Action::Hibernate => Idempotency::Idempotent,
        };
        let answer = unary(
            control("Power"),
            idempotency,
            self.timeout,
            proto::PowerRequest {
                computer_id: computer_id.to_string(),
                action: proto::Action::from(action).into(),
            },
            |request| {
                let mut client = self.control.clone();
                async move { client.power(request).await }
            },
        )
        .await?;
        computer(answer.computer)
    }

    async fn replace_system_disk(
        &self,
        computer_id: ComputerId,
        request: ReplaceSystemDisk,
    ) -> Result<Computer, HostRpcError> {
        let answer = unary(
            control("ReplaceSystemDisk"),
            Idempotency::Idempotent,
            self.timeout,
            proto::ReplaceSystemDiskRequest {
                computer_id: computer_id.to_string(),
                image: request.image.as_str().to_owned(),
            },
            |request| {
                let mut client = self.control.clone();
                async move { client.replace_system_disk(request).await }
            },
        )
        .await?;
        computer(answer.computer)
    }

    /// The client's timeout bounds the start; `deadline`, when given, the
    /// whole program (the agent is told, and kills it there too).
    async fn exec(
        &self,
        computer_id: ComputerId,
        request: ExecRequest,
        input: ExecInputStream,
        deadline: Option<Instant>,
    ) -> Result<ExecOutputStream<HostRpcError>, HostRpcError> {
        let outgoing: BoxStream<'static, proto::ExecRequest> = futures::stream::once(
            std::future::ready(convert::exec_start(computer_id, request)),
        )
        .chain(input.map(proto::ExecRequest::from))
        .boxed();
        let client = self.control.clone();
        let answer = bidirectional(
            control("Exec"),
            self.timeout,
            deadline,
            outgoing,
            |request| start_exec(client, request),
        )
        .await?;
        Ok(answer
            .map(|message| Ok(ExecOutput::try_from(message?)?))
            .boxed())
    }
}

impl HostMoves for HostRpcClient {
    type Error = HostRpcError;

    async fn expect_move(
        &self,
        computer_id: ComputerId,
        request: ExpectMove,
    ) -> Result<MoveHolding, HostRpcError> {
        let answer = unary(
            moves("ExpectMove"),
            Idempotency::Idempotent,
            self.timeout,
            convert::expect_move_request(computer_id, request),
            |request| {
                let mut client = self.moves.clone();
                async move { client.expect_move(request).await }
            },
        )
        .await?;
        holding(answer.holding)
    }

    async fn move_holding(&self, computer_id: ComputerId) -> Result<MoveHolding, HostRpcError> {
        let answer = unary(
            moves("GetMoveHolding"),
            Idempotency::Idempotent,
            self.timeout,
            proto::GetMoveHoldingRequest {
                computer_id: computer_id.to_string(),
            },
            |request| {
                let mut client = self.moves.clone();
                async move { client.get_move_holding(request).await }
            },
        )
        .await?;
        holding(answer.holding)
    }

    async fn drop_staged(&self, computer_id: ComputerId) -> Result<(), HostRpcError> {
        unary(
            moves("DropStaged"),
            Idempotency::Idempotent,
            self.timeout,
            proto::DropStagedRequest {
                computer_id: computer_id.to_string(),
            },
            |request| {
                let mut client = self.moves.clone();
                async move { client.drop_staged(request).await }
            },
        )
        .await?;
        Ok(())
    }

    async fn replicate(
        &self,
        computer_id: ComputerId,
        request: Replicate,
    ) -> Result<Replication, HostRpcError> {
        let answer = unary(
            moves("Replicate"),
            Idempotency::Idempotent,
            self.timeout,
            convert::replicate_request(computer_id, request),
            |request| {
                let mut client = self.moves.clone();
                async move { client.replicate(request).await }
            },
        )
        .await?;
        replication(answer.replication)
    }

    async fn replication(&self, computer_id: ComputerId) -> Result<Replication, HostRpcError> {
        let answer = unary(
            moves("GetReplication"),
            Idempotency::Idempotent,
            self.timeout,
            proto::GetReplicationRequest {
                computer_id: computer_id.to_string(),
            },
            |request| {
                let mut client = self.moves.clone();
                async move { client.get_replication(request).await }
            },
        )
        .await?;
        replication(answer.replication)
    }

    async fn release(&self, computer_id: ComputerId) -> Result<MoveHolding, HostRpcError> {
        let answer = unary(
            moves("Release"),
            Idempotency::Idempotent,
            self.timeout,
            proto::ReleaseRequest {
                computer_id: computer_id.to_string(),
            },
            |request| {
                let mut client = self.moves.clone();
                async move { client.release(request).await }
            },
        )
        .await?;
        holding(answer.holding)
    }

    async fn adopt(
        &self,
        computer_id: ComputerId,
        request: AdoptComputer,
    ) -> Result<Computer, HostRpcError> {
        let answer = unary(
            moves("Adopt"),
            Idempotency::Idempotent,
            self.timeout,
            convert::adopt_request(computer_id, request),
            |request| {
                let mut client = self.moves.clone();
                async move { client.adopt(request).await }
            },
        )
        .await?;
        computer(answer.computer)
    }
}
