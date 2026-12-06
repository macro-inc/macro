use super::fake_server::FakeServer;
use super::*;
use crate::domain::service::verification::test::request;
use crate::domain::sync_core::ServerCaps;

fn engine(server: &Arc<FakeServer>) -> (Engine, Arc<MemoryRepository>) {
    let repository = Arc::new(MemoryRepository::default());
    let engine = Engine::new_for_test(
        crate::domain::service::VerificationScopeKey::derive("synthetic-test-auth-key").unwrap(),
        repository.clone(),
        Arc::new(TestCipher),
        Arc::new(server.clone()),
        tokio_util::task::TaskTracker::new(),
        tokio_util::sync::CancellationToken::new(),
    );
    (engine, repository)
}

#[tokio::test]
async fn only_a_rejected_login_counts_against_the_shared_host_window() {
    let server = FakeServer::new(ServerCaps::default());
    let (engine, repository) = engine(&server);

    // Storage refuses the verified account; the login itself was accepted.
    let _ = engine
        .verify(request("first-owner", "victim@example.net"))
        .await;
    assert!(repository.verification_failures.lock().unwrap().is_empty());

    server.with(|state| state.reject_logins = true);
    assert_eq!(
        engine
            .verify(request("first-owner", "victim@example.net"))
            .await
            .unwrap_err(),
        Error::CredentialsRejected
    );
    let admissions = repository.admissions.lock().unwrap().clone();
    let failures = repository.verification_failures.lock().unwrap().clone();
    assert_eq!(failures, [admissions[1].1.clone()]);
    assert!(
        failures[0]
            .iter()
            .all(|(scope, _)| !admissions[1].0.iter().any(|(owner, _)| owner == scope))
    );
}
