use teammate_guest_protocol::command::Capability;
use teammate_guest_protocol::frame::{Build, Hello, HomeStatus, PROTOCOL_VERSION};

use super::*;
use hosted_runtimes_core::enrollment::{EnrollmentGeneration, GuestSecret};
use hosted_runtimes_core::guest::{
    ClaimVerdict, GuestClaim, GuestConnection, GuestConnectionId, GuestCredential,
    GuestCredentialId, GuestStore, HarnessReplica, StoredCredential,
};

fn claim_of(
    computer: &Computer,
    generation: u32,
    secret: &GuestSecret,
    credential: &GuestCredential,
) -> GuestClaim {
    GuestClaim {
        computer_id: computer.id,
        generation: EnrollmentGeneration::new(generation),
        secret_hash: secret.hash(),
        credential: StoredCredential {
            id: GuestCredentialId::generate(),
            hash: credential.hash(),
            prefix: credential.prefix().to_owned(),
        },
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_is_granted_once_and_a_newer_generation_revokes_the_older(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "fixture-host", 31, 7, 3).await;
    let computer = bought(&repo, 1).await;
    let guests = PgGuests::new(pool.clone());
    let first = GuestSecret::generate();
    repo.record_guest_secret(computer.id, EnrollmentGeneration::new(1), first.hash())
        .await
        .unwrap();

    let wrong = GuestSecret::generate();
    let lost = GuestCredential::generate();
    assert_eq!(
        guests
            .claim(claim_of(&computer, 1, &wrong, &lost))
            .await
            .unwrap(),
        ClaimVerdict::WrongSecret
    );
    assert_eq!(
        guests
            .claim(claim_of(&computer, 1, &first, &lost))
            .await
            .unwrap(),
        ClaimVerdict::Granted
    );
    // The guest crashed before keeping it and claims again: the first
    // credential of the generation is revoked, the new one works.
    let old = GuestCredential::generate();
    assert_eq!(
        guests
            .claim(claim_of(&computer, 1, &first, &old))
            .await
            .unwrap(),
        ClaimVerdict::Granted
    );
    assert_eq!(guests.authenticate(lost.hash()).await.unwrap(), None);
    let old_identity = guests.authenticate(old.hash()).await.unwrap().unwrap();
    assert_eq!(old_identity.computer_id, computer.id);
    // Re-issuing a claimed generation keeps its secret.
    repo.record_guest_secret(computer.id, EnrollmentGeneration::new(1), wrong.hash())
        .await
        .unwrap();
    assert_eq!(
        guests
            .claim(claim_of(&computer, 1, &wrong, &GuestCredential::generate()))
            .await
            .unwrap(),
        ClaimVerdict::WrongSecret
    );

    sqlx::query!(
        "UPDATE hosted_runtime SET enrollment_generation = 2 WHERE id = $1",
        computer.id.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    let second = GuestSecret::generate();
    repo.record_guest_secret(computer.id, EnrollmentGeneration::new(2), second.hash())
        .await
        .unwrap();
    assert_eq!(
        guests
            .claim(claim_of(&computer, 1, &first, &GuestCredential::generate()))
            .await
            .unwrap(),
        ClaimVerdict::Superseded
    );
    let new = GuestCredential::generate();
    assert_eq!(
        guests
            .claim(claim_of(&computer, 2, &second, &new))
            .await
            .unwrap(),
        ClaimVerdict::Granted
    );
    assert_eq!(guests.authenticate(old.hash()).await.unwrap(), None);
    let new_identity = guests.authenticate(new.hash()).await.unwrap().unwrap();
    assert_eq!(new_identity.generation, EnrollmentGeneration::new(2));
    assert_eq!(
        guests
            .revoked(vec![old_identity.credential, new_identity.credential])
            .await
            .unwrap(),
        vec![old_identity.credential]
    );

    let unknown = ComputerId::new_from_uuid(Uuid::from_u128(0xdead));
    assert_eq!(
        guests
            .claim(GuestClaim {
                computer_id: unknown,
                ..claim_of(&computer, 2, &second, &GuestCredential::generate())
            })
            .await
            .unwrap(),
        ClaimVerdict::WrongSecret
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_during_an_enrollment_is_busy_and_changes_nothing(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "fixture-host", 31, 7, 3).await;
    let computer = bought(&repo, 1).await;
    let guests = PgGuests::new(pool.clone());
    let secret = GuestSecret::generate();
    repo.record_guest_secret(computer.id, EnrollmentGeneration::new(1), secret.hash())
        .await
        .unwrap();

    let guard = repo.lock_enrollment(computer.id).await.unwrap();
    let credential = GuestCredential::generate();
    assert_eq!(
        guests
            .claim(claim_of(&computer, 1, &secret, &credential))
            .await
            .unwrap(),
        ClaimVerdict::Busy
    );
    guard.rollback().await.unwrap();

    assert_eq!(guests.authenticate(credential.hash()).await.unwrap(), None);
    assert_eq!(
        guests
            .claim(claim_of(&computer, 1, &secret, &credential))
            .await
            .unwrap(),
        ClaimVerdict::Granted
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn the_newest_socket_is_the_computers_and_revocation_ends_everything(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "fixture-host", 31, 7, 3).await;
    let computer = bought(&repo, 1).await;
    let guests = PgGuests::new(pool.clone());
    let secret = GuestSecret::generate();
    repo.record_guest_secret(computer.id, EnrollmentGeneration::new(1), secret.hash())
        .await
        .unwrap();
    let credential = GuestCredential::generate();
    guests
        .claim(claim_of(&computer, 1, &secret, &credential))
        .await
        .unwrap();
    let identity = guests
        .authenticate(credential.hash())
        .await
        .unwrap()
        .unwrap();
    let hello = Hello {
        protocol: PROTOCOL_VERSION,
        build: Build {
            version: "0.1.0".to_owned(),
            commit: "abc123".to_owned(),
        },
        capabilities: vec![Capability::AgentDeliver, Capability::RuntimeStatus],
        image: Some("macro-box:1".to_owned()),
        generation: 1,
        runtime: None,
        home: HomeStatus::NeedsSwitch,
    };
    let replica = HarnessReplica::from_uuid(Uuid::from_u128(0xa));
    let older = GuestConnectionId::generate();
    let newer = GuestConnectionId::generate();
    for connection in [older, newer] {
        guests
            .connected(GuestConnection {
                id: connection,
                identity,
                replica,
                hello: hello.clone(),
            })
            .await
            .unwrap();
    }

    let stored = sqlx::query!(
        r#"SELECT connection_id, capabilities, home_status, build_commit FROM hosted_runtime_guest_connection WHERE computer_id = $1"#,
        computer.id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored.connection_id, newer.as_uuid());
    assert_eq!(stored.capabilities, vec!["agentDeliver", "runtimeStatus"]);
    assert_eq!(stored.home_status, "needsSwitch");
    assert_eq!(stored.build_commit, "abc123");

    assert_eq!(
        guests
            .renew(replica, vec![(computer.id, older), (computer.id, newer)])
            .await
            .unwrap(),
        vec![newer]
    );
    // The replaced socket closing leaves the newer one recorded.
    guests.disconnected(computer.id, older).await.unwrap();
    assert_eq!(
        guests
            .renew(replica, vec![(computer.id, newer)])
            .await
            .unwrap(),
        vec![newer]
    );

    repo.record_guest_secret(
        computer.id,
        EnrollmentGeneration::new(2),
        GuestSecret::generate().hash(),
    )
    .await
    .unwrap();
    repo.revoke_guest_credentials(computer.id).await.unwrap();
    assert_eq!(guests.authenticate(credential.hash()).await.unwrap(), None);
    assert_eq!(
        guests.revoked(vec![identity.credential]).await.unwrap(),
        vec![identity.credential]
    );
    let unclaimed = sqlx::query_scalar!(
        r#"SELECT count(*) AS "count!" FROM hosted_runtime_guest_claim WHERE computer_id = $1 AND claimed_at IS NULL"#,
        computer.id.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(unclaimed, 0);

    guests.disconnected(computer.id, newer).await.unwrap();
    assert!(
        guests
            .renew(replica, vec![(computer.id, newer)])
            .await
            .unwrap()
            .is_empty()
    );
}
