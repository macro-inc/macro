use super::*;

/// Records the level of every event, through `tracing` alone (no
/// `tracing-subscriber`, which this crate may not use).
#[derive(Clone, Default)]
struct EventLevels(Arc<Mutex<Vec<tracing::Level>>>);

impl EventLevels {
    fn levels(&self) -> Vec<tracing::Level> {
        self.0.lock().expect("event levels lock").clone()
    }
}

impl tracing::Subscriber for EventLevels {
    fn enabled(&self, _metadata: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, _span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _span: &tracing::span::Id, _values: &tracing::span::Record<'_>) {}

    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        self.0
            .lock()
            .expect("event levels lock")
            .push(*event.metadata().level());
    }

    fn enter(&self, _span: &tracing::span::Id) {}

    fn exit(&self, _span: &tracing::span::Id) {}
}

fn service_with_storage<S: crate::ports::RecordingStorage>(
    recording_storage: S,
) -> CallServiceImpl<
    MockCallRepository,
    MockCallRtcClient,
    StubConnectionService,
    NoOpEntityAccessService,
    StubNotificationIngress,
    S,
    NoopCallSummarizer,
> {
    CallServiceImpl::new(
        MockCallRepository::new(),
        MockCallRtcClient::new(),
        StubConnectionService,
        NoOpEntityAccessService,
        StubNotificationIngress,
        recording_storage,
        "wss://livekit.example.com",
    )
}

/// Agent tools build the call service with no recording storage; reading a
/// recorded call there gives no URLs and logs nothing above debug.
#[tokio::test(flavor = "current_thread")]
async fn missing_recording_storage_gives_no_urls_without_error_logs() {
    let service = service_with_storage(None::<StubRecordingStorage>);
    let events = EventLevels::default();
    let _guard = tracing::subscriber::set_default(events.clone());

    let recording_url = service
        .presign_recording_url(Some("room/1700000000.mp4"))
        .await;
    let preview_url = service
        .presign_recording_preview_url(Some("calls/room/1700000000/PREVIEW.jpg"))
        .await;

    assert_eq!(recording_url, None);
    assert_eq!(preview_url, None);
    assert!(
        events
            .levels()
            .iter()
            .all(|level| *level >= tracing::Level::DEBUG),
        "logged above debug: {:?}",
        events.levels()
    );
}

struct FailingRecordingStorage;

impl crate::ports::RecordingStorage for FailingRecordingStorage {
    async fn open_recording(
        &self,
        _recording_key: &str,
    ) -> anyhow::Result<Option<crate::ports::RecordingDownload>> {
        anyhow::bail!("storage unavailable")
    }

    async fn presign_recording_url(&self, _recording_key: &str) -> anyhow::Result<String> {
        anyhow::bail!("storage unavailable")
    }

    async fn presign_recording_preview_url(&self, _preview_key: &str) -> anyhow::Result<String> {
        anyhow::bail!("storage unavailable")
    }

    async fn delete_recording(&self, _recording_key: &str) -> anyhow::Result<()> {
        anyhow::bail!("storage unavailable")
    }

    async fn delete_recording_preview(&self, _preview_key: &str) -> anyhow::Result<()> {
        anyhow::bail!("storage unavailable")
    }
}

/// Configured storage that fails to sign is still an error.
#[tokio::test(flavor = "current_thread")]
async fn failing_recording_storage_still_logs_an_error() {
    let service = service_with_storage(FailingRecordingStorage);
    let events = EventLevels::default();
    let _guard = tracing::subscriber::set_default(events.clone());

    let recording_url = service
        .presign_recording_url(Some("room/1700000000.mp4"))
        .await;

    assert_eq!(recording_url, None);
    assert!(events.levels().contains(&tracing::Level::ERROR));
}
