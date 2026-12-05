//! Media paths: how a surface's pixels reach the viewer. One
//! [`ScreenMedia`] per transport; the socket runs one at a time and drops it
//! on stop. Raw RFB from the viewer passes [`VncMedia`]'s gate, and Xvnc's
//! side its server filter (no clipboard to a viewer who doesn't drive, nor
//! while a vault secret is on the guest's clipboard); typed `input` messages
//! go through the socket's RFB injector instead.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use axum::body::Bytes;
use hosted_runtimes::domain::ids::ComputerId;
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::sync::{Notify, mpsc, watch};
use tracing::Instrument as _;

use super::clipboard_secrets::{ClipboardSecrets, ClipboardState};
use super::rfb::{GateError, Relayed, RfbGate};
use super::telemetry::{RelayProgress, RelayStage};
use super::tunnel::{GuestPort, GuestTunnel, TunnelError, TunnelRole};

#[cfg(test)]
mod test;

/// Bytes read from the guest at a time.
const READ_CHUNK: usize = 64 * 1024;

/// What media sends the viewer.
#[derive(Debug)]
pub enum ToViewer {
    /// A binary frame.
    Binary(Bytes),
}

/// What the viewer sends media.
#[derive(Debug)]
pub enum FromViewer {
    /// A binary frame (raw RFB on the VNC transport).
    Binary(Bytes),
}

/// Until when a viewer drives; `None` while it doesn't. Its input passes
/// only before then, so a lease past its expiry lets no input through even
/// before the socket re-reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DrivingUntil(pub Option<tokio::time::Instant>);

impl DrivingUntil {
    /// Whether the viewer drives now.
    pub fn now(self) -> bool {
        self.0
            .is_some_and(|until| tokio::time::Instant::now() < until)
    }
}

/// Everything a media path runs with.
pub struct MediaContext {
    /// The computer.
    pub computer_id: ComputerId,
    /// Tunnels into the guest.
    pub tunnel: Arc<dyn GuestTunnel>,
    /// To the viewer, in order.
    pub to_viewer: mpsc::Sender<ToViewer>,
    /// From the viewer.
    pub from_viewer: mpsc::Receiver<FromViewer>,
    /// Until when this viewer drives.
    pub driving: watch::Receiver<DrivingUntil>,
    /// Notified when the driver's input reached the guest through the
    /// media (raw RFB), which keeps the lease alive.
    pub activity: Arc<Notify>,
    pub(super) progress: Arc<RelayProgress>,
}

/// How a media path ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaEnd {
    /// The guest side closed: the computer stopped, or its service did.
    GuestClosed,
    /// The viewer side went away.
    ViewerClosed,
}

/// Why a media path failed.
#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    /// The tunnel didn't open.
    #[error(transparent)]
    Tunnel(#[from] TunnelError),
    /// The guest stream failed.
    #[error("guest stream failed")]
    Io(#[from] std::io::Error),
    /// The viewer's RFB broke the gate.
    #[error(transparent)]
    Gate(#[from] GateError),
}

/// A boxed media run.
pub type MediaRun = Pin<Box<dyn Future<Output = Result<MediaEnd, MediaError>> + Send + 'static>>;

/// One transport's media path. Object-safe (`Arc<dyn ScreenMedia>`), hence
/// the boxed future.
pub trait ScreenMedia: Send + Sync + 'static {
    /// Run until the guest or the viewer ends it.
    fn run(&self, context: MediaContext) -> MediaRun;
}

/// Raw RFB from the guest's Xvnc, both ways: the viewer's side passes the
/// [`RfbGate`], the guest's its [`super::rfb::RfbServerFilter`]. The guest's
/// clipboard reaches a driver only after `clipboard` says no vault secret is
/// on it; the frames behind it wait for the answer, so the stream keeps its
/// order.
pub struct VncMedia {
    /// Whether a vault secret is on a computer's clipboard.
    pub clipboard: Arc<dyn ClipboardSecrets>,
}

/// Whether the guest's clipboard may go to the viewer now: only while it
/// drives, before and after asking the guest, and never with a vault secret
/// on it (or when the guest couldn't say).
async fn clipboard_passes(
    clipboard: &dyn ClipboardSecrets,
    computer_id: ComputerId,
    driving: &watch::Receiver<DrivingUntil>,
) -> bool {
    let span = tracing::info_span!(
        "computer.screen.clipboard",
        computer.id = %computer_id,
        screen.clipboard = tracing::field::Empty,
    );
    let outcome = async {
        if !driving.borrow().now() {
            return "not_driving";
        }
        let state = clipboard.state(computer_id).await;
        if state != ClipboardState::Clear {
            return state.into();
        }
        if !driving.borrow().now() {
            return "not_driving";
        }
        "passed"
    }
    .instrument(span.clone())
    .await;
    span.record("screen.clipboard", outcome);
    outcome == "passed"
}

impl ScreenMedia for VncMedia {
    fn run(&self, context: MediaContext) -> MediaRun {
        let clipboard = Arc::clone(&self.clipboard);
        Box::pin(async move {
            let MediaContext {
                computer_id,
                tunnel,
                to_viewer,
                mut from_viewer,
                driving,
                activity,
                progress,
            } = context;
            progress.advance(RelayStage::FleetExec);
            let stream = tunnel
                .open(
                    computer_id,
                    GuestPort::Rfb,
                    TunnelRole::Relay(Arc::clone(&progress)),
                )
                .await?;
            progress.advance(RelayStage::ShellMarker);
            let (mut guest_reader, mut guest_writer) = tokio::io::split(stream);
            let mut gate = RfbGate::new();
            let mut server = gate.server_filter();
            // The two directions run apart: a viewer that reads slowly holds
            // up the guest's frames, never its own input on the way in.
            let to_the_viewer = async {
                let mut buffer = vec![0u8; READ_CHUNK];
                let mut first_guest_byte = true;
                let mut first_passed = true;
                loop {
                    let read = guest_reader.read(&mut buffer).await?;
                    if read == 0 {
                        return Ok(MediaEnd::GuestClosed);
                    }
                    if first_guest_byte {
                        first_guest_byte = false;
                        progress.advance(RelayStage::FirstGuestByte);
                    }
                    let relayed = server.filter(
                        buffer.get(..read).unwrap_or_default(),
                        driving.borrow().now(),
                    )?;
                    for each in relayed {
                        let passed = match each {
                            Relayed::Bytes(bytes) => bytes,
                            Relayed::Clipboard(bytes) => {
                                if !clipboard_passes(clipboard.as_ref(), computer_id, &driving)
                                    .await
                                {
                                    continue;
                                }
                                bytes
                            }
                        };
                        if first_passed {
                            first_passed = false;
                            progress.advance(RelayStage::RfbGate);
                        }
                        if to_viewer
                            .send(ToViewer::Binary(Bytes::from(passed)))
                            .await
                            .is_err()
                        {
                            return Ok(MediaEnd::ViewerClosed);
                        }
                    }
                }
            };
            let to_the_guest = async {
                loop {
                    let Some(message) = from_viewer.recv().await else {
                        return Ok(MediaEnd::ViewerClosed);
                    };
                    let FromViewer::Binary(bytes) = message;
                    let filtered = gate.filter(&bytes, driving.borrow().now())?;
                    if !filtered.forward.is_empty() {
                        guest_writer.write_all(&filtered.forward).await?;
                    }
                    if filtered.input {
                        activity.notify_one();
                    }
                }
            };
            tokio::select! {
                ended = to_the_viewer => ended,
                ended = to_the_guest => ended,
            }
        })
    }
}
