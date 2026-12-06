//! Test doubles shared by this crate's resolver tests.
use std::sync::{Arc, Mutex};
use tokio::sync::oneshot;

/// Holds a service write open until the test releases it.
#[derive(Default)]
pub(crate) struct WriteGate {
    started: Mutex<Option<oneshot::Sender<()>>>,
    release: tokio::sync::Notify,
    finished: Mutex<Option<oneshot::Sender<()>>>,
}

impl WriteGate {
    /// A gate that reports when its write starts and when it finishes.
    pub(crate) fn armed() -> (Arc<Self>, oneshot::Receiver<()>, oneshot::Receiver<()>) {
        let (started_tx, started_rx) = oneshot::channel();
        let (finished_tx, finished_rx) = oneshot::channel();
        let gate = Arc::new(Self {
            started: Mutex::new(Some(started_tx)),
            finished: Mutex::new(Some(finished_tx)),
            ..Default::default()
        });
        (gate, started_rx, finished_rx)
    }

    /// Runs `write` once `gate`, if there is one, releases it, then reports
    /// the write finished.
    pub(crate) async fn pass(gate: Option<&Self>, write: impl FnOnce()) {
        let finished = match gate {
            Some(gate) => gate.hold().await,
            None => None,
        };
        write();
        if let Some(finished) = finished {
            let _ = finished.send(());
        }
    }

    /// Reports the write started and waits for the release.
    async fn hold(&self) -> Option<oneshot::Sender<()>> {
        let finished = self.finished.lock().unwrap().take();
        if let Some(started) = self.started.lock().unwrap().take() {
            let _ = started.send(());
        }
        self.release.notified().await;
        finished
    }
}

/// Runs `request` until its write starts, drops the request the way a closed
/// tab does, then releases the write and waits for it to finish.
pub(crate) async fn drop_request_mid_write<R: std::fmt::Debug + Send + 'static>(
    label: &str,
    request: impl Future<Output = R> + Send + 'static,
    gate: &WriteGate,
    started: oneshot::Receiver<()>,
    finished: oneshot::Receiver<()>,
) {
    let mut request = tokio::spawn(request);
    tokio::select! {
        started = started => started.expect("the write should start"),
        response = &mut request => panic!("{label} returned before its write started: {response:?}"),
    }
    request.abort();
    assert!(
        request
            .await
            .expect_err("the request should be cancelled")
            .is_cancelled()
    );
    gate.release.notify_one();
    assert_eq!(finished.await, Ok(()), "the write should finish: {label}");
}
