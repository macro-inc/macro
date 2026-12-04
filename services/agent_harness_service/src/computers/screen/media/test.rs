use std::sync::Mutex;

use tokio::io::AsyncWriteExt as _;
use tokio::sync::Notify;

use super::*;
use crate::computers::screen::telemetry::RelayProgress;
use crate::computers::screen::tunnel::GuestStream;

const COMPUTER: ComputerId = ComputerId::new_from_uuid(uuid::Uuid::from_u128(0xC2));

/// Xvnc's side of a handshake: version, security None, its result, and a
/// 1920x1080 ServerInit at 32 bits per pixel with no name.
fn greeting() -> Vec<u8> {
    let mut bytes = b"RFB 003.008\n".to_vec();
    bytes.extend_from_slice(&[1, 1, 0, 0, 0, 0, 7, 128, 4, 56]);
    bytes.extend_from_slice(&[32, 24, 0, 1, 0, 255, 0, 255, 0, 255, 16, 8, 0, 0, 0, 0]);
    bytes.extend_from_slice(&0u32.to_be_bytes());
    bytes
}

fn server_cut_text(text: &[u8]) -> Vec<u8> {
    let mut message = vec![3u8, 0, 0, 0];
    message.extend_from_slice(&u32::try_from(text.len()).unwrap().to_be_bytes());
    message.extend_from_slice(text);
    message
}

/// A guest that sends `script`, then stays open.
struct Scripted(Vec<u8>);

impl GuestTunnel for Scripted {
    fn open(
        &self,
        _computer: ComputerId,
        _port: GuestPort,
        _role: TunnelRole,
    ) -> Pin<Box<dyn Future<Output = Result<GuestStream, TunnelError>> + Send + '_>> {
        let script = self.0.clone();
        Box::pin(async move {
            let (harness_end, mut guest_end) = tokio::io::duplex(1 << 16);
            tokio::spawn(async move {
                guest_end.write_all(&script).await.unwrap();
                // Held open until the relay ends.
                let mut sink = Vec::new();
                let _ = tokio::io::AsyncReadExt::read_to_end(&mut guest_end, &mut sink).await;
            });
            let (reader, writer) = tokio::io::split(harness_end);
            let reader: Pin<Box<dyn tokio::io::AsyncRead + Send>> = Box::pin(reader);
            let writer: Pin<Box<dyn tokio::io::AsyncWrite + Send>> = Box::pin(writer);
            Ok(tokio::io::join(reader, writer))
        })
    }
}

/// A guest clipboard that always says `state`, counting the checks.
struct Fixed {
    state: ClipboardState,
    checks: Mutex<u32>,
}

impl ClipboardSecrets for Fixed {
    fn state(
        &self,
        _computer: ComputerId,
    ) -> Pin<Box<dyn Future<Output = ClipboardState> + Send + '_>> {
        *self.checks.lock().unwrap() += 1;
        Box::pin(async move { self.state })
    }
}

/// What the viewer gets, as one stream, when the guest sends a clipboard
/// between two bells, and how many times the guest was asked about it.
async fn relay(state: ClipboardState, drives: bool) -> (Vec<u8>, u32) {
    let mut script = greeting();
    script.push(2);
    script.extend(server_cut_text(b"copied"));
    script.push(2);
    let clipboard = Arc::new(Fixed {
        state,
        checks: Mutex::new(0),
    });
    let (to_viewer, mut viewer) = mpsc::channel(8);
    let (_input, from_viewer) = mpsc::channel(1);
    let until = drives.then(|| tokio::time::Instant::now() + std::time::Duration::from_secs(60));
    let (_lease, driving) = watch::channel(DrivingUntil(until));
    let media = VncMedia {
        clipboard: Arc::clone(&clipboard) as _,
    };
    let run = tokio::spawn(media.run(MediaContext {
        computer_id: COMPUTER,
        tunnel: Arc::new(Scripted(script)),
        to_viewer,
        from_viewer,
        driving,
        activity: Arc::new(Notify::new()),
        progress: Arc::new(RelayProgress::new(tracing::Span::none())),
    }));

    let mut received = Vec::new();
    // Until both bells: the second comes after the clipboard, passed or not.
    // Nothing else sent holds a 2.
    while received.iter().filter(|&&byte| byte == 2).count() < 2 {
        let Some(ToViewer::Binary(bytes)) = viewer.recv().await else {
            break;
        };
        received.extend_from_slice(&bytes);
    }
    run.abort();
    let checks = *clipboard.checks.lock().unwrap();
    (received, checks)
}

#[tokio::test]
async fn the_driver_gets_the_guests_clipboard_in_order_when_no_secret_is_on_it() {
    let (received, checks) = relay(ClipboardState::Clear, true).await;
    let mut expected = greeting();
    expected.push(2);
    expected.extend(server_cut_text(b"copied"));
    expected.push(2);
    assert_eq!(received, expected);
    assert_eq!(checks, 1);
}

#[tokio::test]
async fn a_vault_secret_on_the_guests_clipboard_or_an_unanswered_check_keeps_it_from_the_driver() {
    for state in [ClipboardState::Secret, ClipboardState::Unknown] {
        let (received, checks) = relay(state, true).await;
        let mut expected = greeting();
        expected.extend([2, 2]);
        assert_eq!(received, expected, "{state:?}");
        assert_eq!(checks, 1);
    }
}

#[tokio::test]
async fn a_watcher_never_gets_the_clipboard_and_the_guest_is_not_asked() {
    let (received, checks) = relay(ClipboardState::Clear, false).await;
    let mut expected = greeting();
    expected.extend([2, 2]);
    assert_eq!(received, expected);
    assert_eq!(checks, 0);
}
