//! The move listener other hosts push computers to, over the WireGuard
//! mesh. The control plane's move calls are the gRPC `HostMoves` service
//! (`super::grpc::GrpcMoves`).

use std::net::SocketAddr;
use std::sync::Arc;

use tokio_util::sync::CancellationToken;
use tokio_util::task::TaskTracker;

use crate::domain::moves::MoveOperations;

/// Accept other hosts' pushes on `listen` (the host's WireGuard address)
/// until `shutdown`.
pub async fn serve_peers<Operations>(
    service: Arc<Operations>,
    listen: SocketAddr,
    tasks: TaskTracker,
    shutdown: CancellationToken,
) -> Result<(), std::io::Error>
where
    Operations: MoveOperations,
{
    let listener = tokio::net::TcpListener::bind(listen).await?;
    tracing::info!(listen = %listen, "move listener up");
    loop {
        let (stream, peer) = tokio::select! {
            () = shutdown.cancelled() => return Ok(()),
            accepted = listener.accept() => match accepted {
                Ok(accepted) => accepted,
                Err(error) => {
                    tracing::warn!(error = ?error, "move accept failed");
                    continue;
                }
            },
        };
        let service = service.clone();
        tasks.spawn(async move {
            tracing::debug!(peer = %peer, "move connection");
            service.serve_peer(stream).await;
        });
    }
}
