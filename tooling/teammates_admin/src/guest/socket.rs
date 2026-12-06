//! The socket to the harness: `GET {agent_harness_url}/computers/guest/ws`
//! with the credential as a bearer, the hello first, a ping every heartbeat,
//! and closed after the silence limit. Frames can carry credentials, so
//! their text is never logged. Commands go to [`Commands`], which answers
//! through whichever connection is up.

use std::sync::Arc;

use computer_id::ComputerId;
use futures::{SinkExt as _, StreamExt as _};
use teammate_guest_protocol::frame::{GuestFrame, HarnessFrame, Hello};
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;
use tokio_tungstenite::tungstenite::http::{HeaderValue, StatusCode, header};
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::{self, Message};
use tracing::Instrument as _;
use url::Url;

use super::Timing;
use super::commands::Commands;
use super::runtime::RuntimeTransaction;
use super::state::Credential;

/// The harness's close codes (the contract's).
const CLOSE_PROTOCOL: u16 = 4400;
const CLOSE_REVOKED: u16 = 4401;

type Socket =
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Where and as whom to dial.
pub(crate) struct Target<'a> {
    pub computer_id: &'a ComputerId,
    pub harness: &'a Url,
    pub credential: &'a Credential,
}

/// How a connection ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SessionEnd {
    /// The harness refused the credential: 401 on the upgrade, or 4401.
    Revoked,
    /// The harness speaks another protocol version (4400).
    ProtocolMismatch,
    /// Closed or lost: the harness's close (such as 4408 or 4409, another
    /// socket replacing this one), or none.
    Closed { code: Option<u16> },
    /// Nothing heard for the silence limit.
    Silent,
    /// The dial or the hello failed.
    Unreachable,
}

impl SessionEnd {
    fn kind(self) -> &'static str {
        match self {
            Self::Revoked => "revoked",
            Self::ProtocolMismatch => "protocol_mismatch",
            Self::Closed { .. } => "closed",
            Self::Silent => "silent",
            Self::Unreachable => "unreachable",
        }
    }

    fn from_close(frame: Option<&CloseFrame>) -> Self {
        match frame.map(|frame| u16::from(frame.code)) {
            Some(CLOSE_PROTOCOL) => Self::ProtocolMismatch,
            Some(CLOSE_REVOKED) => Self::Revoked,
            code => Self::Closed { code },
        }
    }
}

/// One connection: whether its hello went out, and how it ended.
pub(crate) struct Session {
    pub established: bool,
    pub end: SessionEnd,
}

/// Why a dial gave no socket.
#[derive(Debug, thiserror::Error)]
enum DialError {
    #[error("the harness refused the credential")]
    Unauthorized,
    #[error("the dial took too long")]
    TimedOut,
    #[error("the dial failed: {0}")]
    Failed(rootcause::Report),
}

/// Dial, send the hello, and hold the socket until it ends.
pub(crate) async fn connect<Transaction: RuntimeTransaction>(
    target: &Target<'_>,
    hello: &Hello,
    timing: &Timing,
    attempt: u32,
    commands: &Arc<Commands<Transaction>>,
) -> Session {
    let span = tracing::info_span!(
        "teammates.guest.connect",
        computer_id = %target.computer_id,
        generation = hello.generation,
        protocol = hello.protocol,
        attempt,
        outcome = tracing::field::Empty,
    );
    let dialed = dial(target, hello, timing).instrument(span.clone()).await;
    let socket = match dialed {
        Ok(socket) => {
            span.record("outcome", "connected");
            socket
        }
        Err(DialError::Unauthorized) => {
            span.record("outcome", "unauthorized");
            return Session {
                established: false,
                end: SessionEnd::Revoked,
            };
        }
        Err(error) => {
            span.record("outcome", "unreachable");
            tracing::warn!(parent: &span, error = %error, "teammate guest dial failed");
            return Session {
                established: false,
                end: SessionEnd::Unreachable,
            };
        }
    };
    drop(span);

    let span = tracing::info_span!(
        "teammates.guest.session",
        computer_id = %target.computer_id,
        generation = hello.generation,
        ended = tracing::field::Empty,
        close_code = tracing::field::Empty,
    );
    let end = hold(socket, timing, commands)
        .instrument(span.clone())
        .await;
    span.record("ended", end.kind());
    if let SessionEnd::Closed { code: Some(code) } = end {
        span.record("close_code", code);
    }
    Session {
        established: true,
        end,
    }
}

/// The socket's URL: the harness's, `ws` for `http` and `wss` for `https`.
pub(crate) fn socket_url(harness: &Url) -> Result<Url, rootcause::Report> {
    let base = harness.as_str().trim_end_matches('/');
    let mut url = Url::parse(&format!("{base}/computers/guest/ws"))?;
    let scheme = match harness.scheme() {
        "https" => "wss",
        "http" => "ws",
        other => rootcause::bail!("the harness URL's scheme is {other}, not http(s)"),
    };
    url.set_scheme(scheme)
        .map_err(|()| rootcause::report!("could not make the harness URL a socket URL"))?;
    Ok(url)
}

async fn dial(target: &Target<'_>, hello: &Hello, timing: &Timing) -> Result<Socket, DialError> {
    let url = socket_url(target.harness).map_err(DialError::Failed)?;
    let mut request = url
        .as_str()
        .into_client_request()
        .map_err(|error| DialError::Failed(error.into()))?;
    let mut bearer = HeaderValue::from_str(&format!("Bearer {}", target.credential.expose()))
        .map_err(|_| {
            DialError::Failed(rootcause::report!("the credential is not a header value"))
        })?;
    bearer.set_sensitive(true);
    request.headers_mut().insert(header::AUTHORIZATION, bearer);
    super::telemetry::inject_trace_headers(request.headers_mut());

    let connected = tokio::time::timeout(timing.dial, tokio_tungstenite::connect_async(request))
        .await
        .map_err(|_| DialError::TimedOut)?;
    let mut socket = match connected {
        Ok((socket, _)) => socket,
        Err(tungstenite::Error::Http(response))
            if response.status() == StatusCode::UNAUTHORIZED =>
        {
            return Err(DialError::Unauthorized);
        }
        Err(error) => return Err(DialError::Failed(error.into())),
    };

    let hello = serde_json::to_string(&GuestFrame::Hello {
        hello: hello.clone(),
    })
    .map_err(|error| DialError::Failed(error.into()))?;
    socket
        .send(Message::text(hello))
        .await
        .map_err(|error| DialError::Failed(error.into()))?;
    Ok(socket)
}

async fn hold<Transaction: RuntimeTransaction>(
    socket: Socket,
    timing: &Timing,
    commands: &Arc<Commands<Transaction>>,
) -> SessionEnd {
    // The hello went out on the dial: unacked outcomes follow it.
    let (frames, outgoing) = unbounded_channel();
    let attachment = commands.attach(frames);
    let end = exchange(socket, timing, commands, outgoing).await;
    commands.detach(attachment);
    end
}

async fn exchange<Transaction: RuntimeTransaction>(
    mut socket: Socket,
    timing: &Timing,
    commands: &Arc<Commands<Transaction>>,
    mut outgoing: tokio::sync::mpsc::UnboundedReceiver<GuestFrame>,
) -> SessionEnd {
    let mut heartbeat =
        tokio::time::interval_at(Instant::now() + timing.heartbeat, timing.heartbeat);
    heartbeat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_heard = Instant::now();
    loop {
        tokio::select! {
            Some(frame) = outgoing.recv() => {
                let text = match serde_json::to_string(&frame) {
                    Ok(text) => text,
                    Err(error) => {
                        tracing::error!(error = %error, "a guest frame could not be encoded");
                        continue;
                    }
                };
                if socket.send(Message::text(text)).await.is_err() {
                    return SessionEnd::Closed { code: None };
                }
            }
            _ = heartbeat.tick() => {
                if socket.send(Message::Ping(Default::default())).await.is_err() {
                    return SessionEnd::Closed { code: None };
                }
            }
            () = tokio::time::sleep_until(last_heard + timing.silence) => {
                let _ = socket.close(None).await;
                return SessionEnd::Silent;
            }
            message = socket.next() => {
                let message = match message {
                    Some(Ok(message)) => message,
                    Some(Err(error)) => {
                        tracing::warn!(error = %error, "teammate guest socket failed");
                        return SessionEnd::Closed { code: None };
                    }
                    None => return SessionEnd::Closed { code: None },
                };
                last_heard = Instant::now();
                match message {
                    Message::Text(text) => receive(&text, commands),
                    Message::Close(frame) => {
                        let end = SessionEnd::from_close(frame.as_ref());
                        // Completes the closing handshake.
                        let _ = socket.close(None).await;
                        return end;
                    }
                    Message::Binary(_) => {
                        tracing::warn!("the harness sent a binary frame, which the protocol has none of");
                    }
                    Message::Ping(_) | Message::Pong(_) | Message::Frame(_) => {}
                }
            }
        }
    }
}

/// A harness frame.
fn receive<Transaction: RuntimeTransaction>(text: &str, commands: &Arc<Commands<Transaction>>) {
    match serde_json::from_str::<HarnessFrame>(text) {
        Ok(HarnessFrame::Command { envelope }) => commands.receive(envelope),
        Ok(HarnessFrame::Ack { id }) => commands.ack(id),
        Err(_) => tracing::warn!("the harness sent a frame that is not a HarnessFrame"),
    }
}
