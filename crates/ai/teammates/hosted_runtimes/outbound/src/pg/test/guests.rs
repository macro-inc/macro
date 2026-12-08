use teammate_guest_protocol::command::{Capabilities, Capability, GuestOutcome, RuntimeOutcome};
use teammate_guest_protocol::frame::{Build, Hello, HomeStatus, PROTOCOL_VERSION};
use teammate_guest_protocol::runtime::GuestRuntimeOutcome;

use super::*;
use hosted_runtimes_core::enrollment::{EnrollmentGeneration, GuestSecret};
use hosted_runtimes_core::guest::command::{
    self, GuestCommandStore, GuestPresence, Pruned, RecordedOutcome, Sent, SentCommand,
};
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
    assert!(
        !repo
            .guest_claimed(computer.id, EnrollmentGeneration::new(1))
            .await
            .unwrap()
    );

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
    assert!(
        repo.guest_claimed(computer.id, EnrollmentGeneration::new(1))
            .await
            .unwrap()
    );
    // No secret was issued for a newer generation yet.
    assert!(
        !repo
            .guest_claimed(computer.id, EnrollmentGeneration::new(2))
            .await
            .unwrap()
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

/// An agent computer runs no macrod, whose connect recorded a person's
/// computer's harness: its guest's claim records the live harness its
/// enrollment paired, and a refused claim records nothing.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_granted_claim_records_the_computers_live_harness(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "fixture-host", 31, 7, 3).await;
    let computer = bought(&repo, 1).await;
    let guests = PgGuests::new(pool.clone());
    let secret = GuestSecret::generate();
    repo.record_guest_secret(computer.id, EnrollmentGeneration::new(1), secret.hash())
        .await
        .unwrap();
    // The enrollment's pairing: a released harness of the computer, and its
    // live one.
    sqlx::query!(
        r#"
        INSERT INTO harnesses (id, name, owner_user_id, created_by, computer_id, deleted_at)
        VALUES
            ('00000000-0000-7000-8000-0000000000a0', 'Released', 'macro|owner@example.com',
                'macro|owner@example.com', $1, now()),
            ('00000000-0000-7000-8000-0000000000a1', 'Live', 'macro|owner@example.com',
                'macro|owner@example.com', $1, NULL)
        "#,
        computer.id.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let recorded = || {
        sqlx::query_scalar!(
            "SELECT harness_id FROM hosted_runtime WHERE id = $1",
            computer.id.as_uuid()
        )
        .fetch_one(&pool)
    };

    assert_eq!(
        guests
            .claim(claim_of(
                &computer,
                1,
                &GuestSecret::generate(),
                &GuestCredential::generate()
            ))
            .await
            .unwrap(),
        ClaimVerdict::WrongSecret
    );
    assert_eq!(recorded().await.unwrap(), None);

    assert_eq!(
        guests
            .claim(claim_of(
                &computer,
                1,
                &secret,
                &GuestCredential::generate()
            ))
            .await
            .unwrap(),
        ClaimVerdict::Granted
    );
    assert_eq!(
        recorded().await.unwrap(),
        Some(Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_00a1))
    );
    assert_eq!(
        repo.find_by_harness(HarnessId::new_from_uuid(Uuid::from_u128(
            0x0000_0000_0000_7000_8000_0000_0000_00a1
        )))
        .await
        .unwrap()
        .map(|found| found.id),
        Some(computer.id)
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
        // A capability this build doesn't know is not stored.
        capabilities: Capabilities {
            known: vec![Capability::AgentDeliver, Capability::RuntimeStatus],
            unknown: vec!["browserLease".to_owned()],
        },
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

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_command_is_recorded_by_id_and_keeps_its_first_outcome(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "fixture-host", 31, 7, 3).await;
    let computer = bought(&repo, 1).await;
    let guests = PgGuests::new(pool.clone());
    assert_eq!(guests.presence(computer.id).await.unwrap(), None);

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
    let replica = HarnessReplica::from_uuid(Uuid::from_u128(0xa));
    let connection = GuestConnectionId::generate();
    guests
        .connected(GuestConnection {
            id: connection,
            identity,
            replica,
            hello: Hello {
                protocol: PROTOCOL_VERSION,
                build: Build {
                    version: "0.1.0".to_owned(),
                    commit: "abc123".to_owned(),
                },
                capabilities: vec![Capability::RuntimeUpdate, Capability::RuntimeStatus].into(),
                image: None,
                generation: 1,
                runtime: None,
                home: HomeStatus::Active,
            },
        })
        .await
        .unwrap();
    assert_eq!(
        guests.presence(computer.id).await.unwrap(),
        Some(GuestPresence {
            replica,
            connection,
            capabilities: vec![Capability::RuntimeUpdate, Capability::RuntimeStatus],
        })
    );

    let traceparent = "00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01";
    let command = SentCommand {
        id: Uuid::now_v7(),
        computer_id: computer.id,
        capability: Capability::RuntimeUpdate,
        deadline: std::time::Duration::from_secs(60),
        traceparent: Some(traceparent.to_owned()),
    };
    assert_eq!(guests.record_sent(&command).await.unwrap(), Sent::Pending);
    // A retry renews it.
    assert_eq!(guests.record_sent(&command).await.unwrap(), Sent::Pending);
    assert_eq!(
        guests
            .record_sent(&SentCommand {
                capability: Capability::RuntimeStatus,
                ..command.clone()
            })
            .await
            .unwrap(),
        Sent::Mismatch
    );
    assert!(
        guests
            .unsettled(
                computer.id,
                &[Capability::RuntimeUpdate, Capability::RuntimeInstall]
            )
            .await
            .unwrap()
    );
    assert!(
        !guests
            .unsettled(computer.id, &[Capability::HomeRebuild])
            .await
            .unwrap()
    );

    let progressed = guests
        .record_progress(computer.id, command.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(progressed.traceparent.as_deref(), Some(traceparent));
    assert_eq!(
        guests
            .record_progress(computer.id, Uuid::now_v7())
            .await
            .unwrap(),
        None
    );

    let applied = GuestOutcome::Runtime(RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::Applied {},
        from: Some("c".repeat(40)),
    });
    let rolled_back = GuestOutcome::Runtime(RuntimeOutcome::Finished {
        result: GuestRuntimeOutcome::RolledBack {},
        from: None,
    });
    let first = guests
        .record_outcome(computer.id, command.id, &applied)
        .await
        .unwrap()
        .unwrap();
    assert!(first.first);
    assert_eq!(first.traceparent.as_deref(), Some(traceparent));
    let replayed = guests
        .record_outcome(computer.id, command.id, &rolled_back)
        .await
        .unwrap()
        .unwrap();
    assert!(!replayed.first);
    assert_eq!(
        guests.outcome(command.id).await.unwrap(),
        Some(RecordedOutcome::Guest(applied.clone()))
    );
    assert_eq!(
        guests.record_sent(&command).await.unwrap(),
        Sent::Finished(RecordedOutcome::Guest(applied))
    );
    assert!(
        !guests
            .unsettled(computer.id, &[Capability::RuntimeUpdate])
            .await
            .unwrap()
    );
    // Another computer's frame for the id finds no command.
    let unknown = ComputerId::new_from_uuid(Uuid::from_u128(0xdead));
    assert_eq!(
        guests
            .record_outcome(unknown, command.id, &rolled_back)
            .await
            .unwrap(),
        None
    );

    guests.record_ack(computer.id, command.id).await.unwrap();
    let first_ack = sqlx::query_scalar!(
        "SELECT acked_at FROM hosted_runtime_guest_command WHERE id = $1",
        command.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(first_ack.is_some());
    guests.record_ack(computer.id, command.id).await.unwrap();
    let second_ack = sqlx::query_scalar!(
        "SELECT acked_at FROM hosted_runtime_guest_command WHERE id = $1",
        command.id
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(first_ack, second_ack);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn retention_deletes_old_finished_commands_but_each_kinds_newest(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "fixture-host", 31, 7, 3).await;
    let computer = bought(&repo, 1).await;
    let other_computer = bought(&repo, 2).await;
    let old_update = Uuid::from_u128(0x1);
    let older_update = Uuid::from_u128(0x2);
    let recent_update = Uuid::from_u128(0x3);
    let in_flight_status = Uuid::from_u128(0x4);
    let newest_status = Uuid::from_u128(0x5);
    let other_computers_update = Uuid::from_u128(0x6);
    sqlx::query!(
        r#"
        INSERT INTO hosted_runtime_guest_command
            (id, computer_id, capability, deadline_ms, sent_at, outcome, outcome_at)
        VALUES
            ($1, $7, 'runtimeUpdate', 60000, $9::timestamptz - interval '9 days', '{}', $9 - interval '9 days'),
            ($2, $7, 'runtimeUpdate', 60000, $9 - interval '10 days', '{}', $9 - interval '10 days'),
            ($3, $7, 'runtimeUpdate', 60000, $9 - interval '1 day', '{}', $9 - interval '1 day'),
            ($4, $7, 'runtimeStatus', 2592000000, $9 - interval '20 days', NULL, NULL),
            ($5, $7, 'runtimeStatus', 60000, $9 - interval '15 days', '{}', $9 - interval '15 days'),
            ($6, $8, 'runtimeUpdate', 60000, $9 - interval '30 days', '{}', $9 - interval '30 days')
        "#,
        old_update,
        older_update,
        recent_update,
        in_flight_status,
        newest_status,
        other_computers_update,
        computer.id.as_uuid(),
        other_computer.id.as_uuid(),
        now(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let guests = PgGuests::new(pool.clone());
    assert_eq!(
        command::prune(&guests, now()).await.unwrap(),
        Pruned {
            expired: 0,
            deleted: 2
        }
    );
    // A second round, as another replica's, finds nothing more.
    assert_eq!(
        command::prune(&guests, now()).await.unwrap(),
        Pruned {
            expired: 0,
            deleted: 0
        }
    );

    let kept = sqlx::query_scalar!("SELECT id FROM hosted_runtime_guest_command ORDER BY id")
        .fetch_all(&pool)
        .await
        .unwrap();
    assert_eq!(
        kept,
        vec![
            recent_update,
            in_flight_status,
            newest_status,
            other_computers_update
        ]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_command_without_an_outcome_expires_after_its_deadline_and_grace(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "fixture-host", 31, 7, 3).await;
    let computer = bought(&repo, 1).await;
    let overdue = Uuid::from_u128(0x1);
    let in_grace = Uuid::from_u128(0x2);
    let before_deadline = Uuid::from_u128(0x3);
    let finished = Uuid::from_u128(0x4);
    // A one-minute deadline that passed 29 minutes ago, one that passed 2
    // minutes ago (inside the 5-minute grace), a 15-minute deadline 10
    // minutes in, and one past its deadline with the guest's outcome.
    sqlx::query!(
        r#"
        INSERT INTO hosted_runtime_guest_command
            (id, computer_id, capability, deadline_ms, sent_at, outcome, outcome_at)
        VALUES
            ($1, $5, 'runtimeUpdate', 60000, $6::timestamptz - interval '30 minutes', NULL, NULL),
            ($2, $5, 'runtimeUpdate', 60000, $6 - interval '3 minutes', NULL, NULL),
            ($3, $5, 'homeRebuild', 900000, $6 - interval '10 minutes', NULL, NULL),
            ($4, $5, 'runtimeStatus', 60000, $6 - interval '30 minutes', $7, $6 - interval '29 minutes')
        "#,
        overdue,
        in_grace,
        before_deadline,
        finished,
        computer.id.as_uuid(),
        now(),
        serde_json::to_value(GuestOutcome::Runtime(RuntimeOutcome::Busy {})).unwrap(),
    )
    .execute(&pool)
    .await
    .unwrap();

    let guests = PgGuests::new(pool.clone());
    assert_eq!(
        command::prune(&guests, now()).await.unwrap(),
        Pruned {
            expired: 1,
            deleted: 0
        }
    );
    assert_eq!(
        guests.outcome(overdue).await.unwrap(),
        Some(RecordedOutcome::Expired)
    );
    assert_eq!(guests.outcome(in_grace).await.unwrap(), None);
    assert_eq!(guests.outcome(before_deadline).await.unwrap(), None);
    assert_eq!(
        guests.outcome(finished).await.unwrap(),
        Some(RecordedOutcome::Guest(GuestOutcome::Runtime(
            RuntimeOutcome::Busy {}
        )))
    );

    // The guest's outcome after the expiry is not kept, and a retry finds
    // the command expired.
    let late = guests
        .record_outcome(
            computer.id,
            overdue,
            &GuestOutcome::Runtime(RuntimeOutcome::Busy {}),
        )
        .await
        .unwrap()
        .unwrap();
    assert!(!late.first);
    assert_eq!(
        guests
            .record_sent(&SentCommand {
                id: overdue,
                computer_id: computer.id,
                capability: Capability::RuntimeUpdate,
                deadline: std::time::Duration::from_secs(60),
                traceparent: None,
            })
            .await
            .unwrap(),
        Sent::Finished(RecordedOutcome::Expired)
    );
}
