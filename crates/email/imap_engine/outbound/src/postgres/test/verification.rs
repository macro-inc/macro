use super::*;
use imap_engine_core::service::verification::{VerificationScopeKey, admission, test::request};

#[sqlx::test(migrations = false)]
async fn another_owners_rejected_logins_do_not_lock_out_a_user(pool: PgPool) {
    schema(&pool).await;
    let repository = PgRepository::new(pool);
    let key = VerificationScopeKey::derive("synthetic-test-auth-key").unwrap();
    let attacker = admission(&request("attacker", "victim@example.net"), &key).unwrap();
    let victim = admission(&request("victim", "victim@example.net"), &key).unwrap();
    for _ in 0..10 {
        repository
            .admit_verification(&attacker.attempts, &attacker.failures)
            .await
            .unwrap();
        repository
            .record_verification_failure(&attacker.failures)
            .await
            .unwrap();
    }
    // The attacker used up only their own window.
    assert_eq!(
        repository
            .admit_verification(&attacker.attempts, &attacker.failures)
            .await,
        Err(Error::Throttled)
    );
    repository
        .admit_verification(&victim.attempts, &victim.failures)
        .await
        .unwrap();
}

#[sqlx::test(migrations = false)]
async fn a_host_refuses_verification_at_its_rejected_login_cap_without_counting_attempts(
    pool: PgPool,
) {
    schema(&pool).await;
    let repository = PgRepository::new(pool);
    let host = [("host-scope".to_owned(), 2)];
    for owner in ["first", "second", "third"] {
        // Accepted logins never count against the host.
        repository
            .admit_verification(&[(format!("owner-{owner}"), 10)], &host)
            .await
            .unwrap();
    }
    repository.record_verification_failure(&host).await.unwrap();
    repository
        .admit_verification(&[("owner-fourth".to_owned(), 10)], &host)
        .await
        .unwrap();
    repository.record_verification_failure(&host).await.unwrap();
    assert_eq!(
        repository
            .admit_verification(&[("owner-fifth".to_owned(), 10)], &host)
            .await,
        Err(Error::Throttled)
    );
}
