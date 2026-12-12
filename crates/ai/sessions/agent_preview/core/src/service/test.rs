use super::*;
use crate::testing::*;
use entity_access_core::models::AccessLevel;

#[tokio::test]
async fn ssh_credentials_have_a_safe_username_prefix_without_losing_entropy() {
    let (service, _, _) = fixture(2222);
    let share = service.share(identity(), 3000).await.unwrap();
    let payload = share.token.strip_prefix("preview_").unwrap();
    assert_eq!(URL_SAFE_NO_PAD.decode(payload).unwrap().len(), 32);
    // The prefix is part of the credential, not merely a client-side decoration.
    assert!(service.authenticate_ssh(payload).await.is_err());
    assert!(service.authenticate_ssh(&share.token).await.is_ok());
}

#[tokio::test]
async fn ssh_credentials_are_single_use_and_forward_is_scoped() {
    let (service, _, _) = fixture(2222);
    let share = service.share(identity(), 3000).await.unwrap();
    assert!(service.authenticate_ssh("wrong").await.is_err());
    let lease = service.authenticate_ssh(&share.token).await.unwrap();
    assert!(service.authenticate_ssh(&share.token).await.is_err());
    let tunnel = Arc::new(TcpTunnel("127.0.0.1:1".parse().unwrap()));
    assert!(
        service
            .register(&lease, "0.0.0.0", 1, tunnel.clone())
            .is_err()
    );
    assert!(
        service
            .register(&lease, "127.0.0.1", 3000, tunnel.clone())
            .is_err()
    );
    service
        .register(&lease, "127.0.0.1", 1, tunnel.clone())
        .unwrap();
    assert!(service.register(&lease, "127.0.0.1", 1, tunnel).is_err());
    assert!(service.launch(receipt(AccessLevel::View)).await.is_err());
    service.ready(&lease).await;
    assert_eq!(
        service
            .get(receipt(AccessLevel::View))
            .await
            .unwrap()
            .unwrap()
            .status,
        PreviewStatus::Ready
    );
}
#[tokio::test]
async fn browser_tickets_are_host_bound_single_use_and_permissions_rechecked() {
    let (service, authority, _) = fixture(2222);
    let share = service.share(identity(), 3000).await.unwrap();
    let lease = service.authenticate_ssh(&share.token).await.unwrap();
    service.ready(&lease).await;
    let launch = service.launch(receipt(AccessLevel::View)).await.unwrap();
    assert!(
        service
            .redeem(&PreviewId::generate(), &launch.ticket)
            .await
            .is_err()
    );
    let cookie = service
        .redeem(&share.preview.id, &launch.ticket)
        .await
        .unwrap();
    assert!(
        service
            .redeem(&share.preview.id, &launch.ticket)
            .await
            .is_err()
    );
    assert!(
        service
            .viewer(&PreviewId::generate(), &cookie, true)
            .await
            .is_err()
    );
    assert!(
        service
            .viewer(&share.preview.id, &cookie, true)
            .await
            .is_ok()
    );
    authority
        .0
        .store(false, std::sync::atomic::Ordering::SeqCst);
    assert!(
        service
            .viewer(&share.preview.id, &cookie, true)
            .await
            .is_err()
    );
    service.sweep().await;
    assert!(lease.cancel.is_cancelled());
}
#[tokio::test]
async fn expiry_stop_and_token_timeout_close_access() {
    let (service, authority, _) = fixture(2222);
    let share = service.share(identity(), 3000).await.unwrap();
    authority
        .1
        .0
        .lock()
        .unwrap()
        .credentials
        .get_mut(&digest(&share.token))
        .unwrap()
        .1
        .expires = 0;
    assert!(service.authenticate_ssh(&share.token).await.is_err());
    authority
        .1
        .0
        .lock()
        .unwrap()
        .credentials
        .get_mut(&digest(&share.token))
        .unwrap()
        .1
        .expires = now_ms() + 120000;
    let lease = service.authenticate_ssh(&share.token).await.unwrap();
    service.ready(&lease).await;
    let launch = service.launch(receipt(AccessLevel::View)).await.unwrap();
    authority
        .1
        .0
        .lock()
        .unwrap()
        .credentials
        .get_mut(&digest(&launch.ticket))
        .unwrap()
        .1
        .expires = 0;
    assert!(
        service
            .redeem(&share.preview.id, &launch.ticket)
            .await
            .is_err()
    );
    service.stop(receipt(AccessLevel::Edit)).await.unwrap();
    assert!(lease.cancel.is_cancelled());
    assert!(service.launch(receipt(AccessLevel::View)).await.is_err());
}
#[tokio::test]
async fn quotas_bound_sessions_and_request_loops() {
    let (service, authority, _) = fixture(2222);
    assert!(service.share(identity(), 0).await.is_err());
    for _ in 0..5 {
        let mut identity = identity();
        identity.session = AgentSessionId::new();
        authority.1.0.lock().unwrap().accounts.clear();
        service.share(identity, 3000).await.unwrap();
    }
    authority.1.0.lock().unwrap().accounts.clear();
    assert!(matches!(
        service.share(identity(), 3000).await,
        Err(PreviewError::Limited)
    ));
}
#[test]
fn isolated_domains_and_shell_fields_are_validated() {
    let (service, _, _) = fixture(2222);
    let mut settings = service.settings().clone();
    for domain in [
        "macro.com",
        "preview.macro.com",
        "bad;hostname",
        "UPPERCASE.test",
        "macro.test",
        // Nested either way: the app under the preview domain, and the preview
        // domain under the app.
        "test",
        "preview.macro.test",
    ] {
        settings.domain = domain.into();
        assert!(settings.validate().is_err());
    }
}

#[tokio::test]
async fn stopping_a_preview_does_not_bypass_the_creation_interval() {
    let (service, authority, _) = fixture(2222);
    service.share(identity(), 3000).await.unwrap();
    assert!(matches!(
        service.share(identity(), 3000).await,
        Err(PreviewError::Limited)
    ));
    // Stopping releases the session slot but not the owner's pacing: otherwise
    // a stop/share loop is an unbounded lease mint.
    service.stop(receipt(AccessLevel::Edit)).await.unwrap();
    assert!(matches!(
        service.share(identity(), 3000).await,
        Err(PreviewError::Limited)
    ));
    authority.1.0.lock().unwrap().accounts.clear();
    service.share(identity(), 3000).await.unwrap();
}
#[test]
fn local_stack_accepts_https_handoff_and_loopback_http_with_docker_ssh_fallback() {
    let (service, _, _) = fixture(2222);
    let mut settings = service.settings().clone();
    settings.domain = "preview.localhost".into();
    settings.local_ssh_fallback = true;
    for origin in [
        "http://localhost:3000",
        "https://localhost:8090",
        "https://coworker-dev:23109",
        "https://coworker-dev.local:23109",
    ] {
        settings.app_origin = origin.into();
        assert!(settings.validate().is_ok(), "{origin}");
    }
    for origin in [
        "http://coworker-dev:3000",
        "https://Coworker-Dev:23109",
        "https://preview.localhost:8090",
        "https://app.preview.localhost:8090",
    ] {
        settings.app_origin = origin.into();
        assert!(settings.validate().is_err(), "{origin}");
    }
    settings.app_origin = "https://coworker-dev:23109".into();
    settings.domain = "preview.example.test".into();
    assert!(settings.validate().is_err());
}

#[tokio::test]
async fn disconnect_retries_fenced_cleanup_after_repository_failure() {
    let (service, authority, _) = fixture(2222);
    let share = service.share(identity(), 3000).await.unwrap();
    let lease = service.authenticate_ssh(&share.token).await.unwrap();
    service.ready(&lease).await;
    authority.1.1.store(true, Ordering::SeqCst);
    service.finish(&lease, PreviewStatus::Offline).await;
    assert!(lease.cancel.is_cancelled());
    assert_eq!(
        service
            .get(receipt(AccessLevel::View))
            .await
            .unwrap()
            .unwrap()
            .status,
        PreviewStatus::Ready
    );
    service.sweep().await;
    assert_eq!(
        service
            .get(receipt(AccessLevel::View))
            .await
            .unwrap()
            .unwrap()
            .status,
        PreviewStatus::Offline
    );
    assert!(!lease.pending_cleanup.load(Ordering::SeqCst));
}

#[tokio::test]
async fn revoked_agent_claim_retains_failed_cleanup_for_retry() {
    let (service, authority, _) = fixture(2222);
    let share = service.share(identity(), 3000).await.unwrap();
    authority.0.store(false, Ordering::SeqCst);
    authority.1.1.store(true, Ordering::SeqCst);
    assert!(matches!(
        service.authenticate_ssh(&share.token).await,
        Err(PreviewError::Denied)
    ));
    assert_eq!(
        service
            .get(receipt(AccessLevel::View))
            .await
            .unwrap()
            .unwrap()
            .status,
        PreviewStatus::Starting
    );
    service.sweep().await;
    assert_eq!(
        service
            .get(receipt(AccessLevel::View))
            .await
            .unwrap()
            .unwrap()
            .status,
        PreviewStatus::Offline
    );
}
/// Records the level of every event, through `tracing` alone (no
/// `tracing-subscriber`, which this crate may not use).
#[derive(Clone, Default)]
struct EventLevels(Arc<std::sync::Mutex<Vec<tracing::Level>>>);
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
/// An unknown or already used SSH credential is refused at INFO, never
/// ERROR; a failure on our side still logs at ERROR.
#[tokio::test(flavor = "current_thread")]
async fn a_refused_ssh_credential_logs_at_info_and_a_fault_at_error() {
    let (service, _, _) = fixture(2222);
    let events = EventLevels::default();
    let _guard = tracing::subscriber::set_default(events.clone());
    // Register the callsites, then recompute their interest on this thread:
    // another test's thread can cache them as never wanted.
    let _ = service.authenticate_ssh("wrong").await;
    PreviewError::Unavailable.log();
    tracing::callsite::rebuild_interest_cache();
    events.0.lock().expect("event levels lock").clear();
    assert!(matches!(
        service.authenticate_ssh("wrong").await,
        Err(PreviewError::Denied)
    ));
    assert_eq!(events.levels(), vec![tracing::Level::INFO]);

    events.0.lock().expect("event levels lock").clear();
    PreviewError::Unavailable.log();
    assert_eq!(events.levels(), vec![tracing::Level::ERROR]);
}
