use super::*;
use hosted_runtimes_core::runtime_update::{
    RuntimeBundle, RuntimeRefusal, RuntimeUpdateAbandoned, RuntimeUpdateDowntime,
    RuntimeUpdateHoldCleared, RuntimeUpdateOutcome, RuntimeUpdateProgress, RuntimeUpdateResult,
    RuntimeUpdates,
};

/// A running agent computer on a Firecracker host, one with a connection.
async fn running_agent_computer(pool: &PgPool, repo: &PgComputerRepo) -> (ComputerId, HostId) {
    insert_team(pool).await;
    let agent = super::agents::insert_agent(pool).await;
    let microvm = host(repo, "runtime-host", 32, 0, 3).await;
    sqlx::query!(
        "UPDATE hosted_runtime_host SET endpoint = 'https://host.invalid', server_certificate_pem = 'fixture' WHERE id = $1",
        microvm.id.into_inner(),
    )
    .execute(pool)
    .await
    .unwrap();
    let mut purchase = standard(1);
    purchase.agent = Some(agent);
    let reservation = reserve(repo, purchase).await;
    let computer = repo
        .convert_reservation(reservation.id, now())
        .await
        .unwrap()
        .unwrap();
    changed(repo, computer.id, Event::InstanceStarted, now()).await;
    changed(repo, computer.id, Event::MacrodConnected, now()).await;
    (computer.id, microvm.id)
}

fn bundle(version: &str) -> RuntimeBundle {
    RuntimeBundle {
        digest: "b".repeat(64),
        url: format!(
            "https://fixture.s3.amazonaws.com/agent-runtime-bundles/{version}/runtime.tar.zst?X-Amz-Signature=fixture"
        ),
        version: version.to_owned(),
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn progress_stamps_under_the_lease_pair_with_the_next_online_report(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let to = "c".repeat(40);
    let from = "a".repeat(40);
    let id = repo
        .request_runtime_update(computer, &bundle(&to), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let fenced_at = now();
    let restarted_at = now() + Duration::milliseconds(8_400);
    let back_online_at = now() + Duration::milliseconds(11_900);

    assert!(
        !repo
            .record_runtime_update_progress(
                Uuid::now_v7(),
                id,
                &RuntimeUpdateProgress::Fenced {},
                fenced_at
            )
            .await
            .unwrap()
    );
    assert_eq!(
        repo.runtime_update_back_online(computer, back_online_at)
            .await
            .unwrap(),
        None
    );
    for (progress, at) in [
        (
            RuntimeUpdateProgress::Replacing { from: from.clone() },
            fenced_at,
        ),
        (RuntimeUpdateProgress::Fenced {}, fenced_at),
        (RuntimeUpdateProgress::Restarted {}, restarted_at),
    ] {
        assert!(
            repo.record_runtime_update_progress(holder, id, &progress, at)
                .await
                .unwrap()
        );
    }
    // An online report from before the restart is the old process's.
    assert_eq!(
        repo.runtime_update_back_online(computer, fenced_at)
            .await
            .unwrap(),
        None
    );

    let downtime = repo
        .runtime_update_back_online(computer, back_online_at)
        .await
        .unwrap();

    assert_eq!(
        downtime,
        Some(RuntimeUpdateDowntime {
            id,
            to_version: to.clone(),
            from_version: Some(from.clone()),
            outcome: None,
            fenced_at: Some(fenced_at),
            restarted_at,
            back_online_at,
        })
    );
    assert_eq!(
        repo.runtime_update_back_online(computer, back_online_at + Duration::seconds(1))
            .await
            .unwrap(),
        None
    );
    assert!(
        repo.finish_runtime_update(holder, id, RuntimeUpdateOutcome::Applied.into())
            .await
            .unwrap()
    );
    assert!(
        !repo
            .record_runtime_update_progress(holder, id, &RuntimeUpdateProgress::Restarted {}, now())
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_newer_update_that_has_not_restarted_keeps_an_older_one_from_pairing(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let older = repo
        .request_runtime_update(computer, &bundle(&"c".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert!(
        repo.record_runtime_update_progress(
            holder,
            older,
            &RuntimeUpdateProgress::Restarted {},
            now()
        )
        .await
        .unwrap()
    );
    assert!(
        repo.finish_runtime_update(holder, older, RuntimeUpdateOutcome::RolledBack.into())
            .await
            .unwrap()
    );
    repo.request_runtime_update(computer, &bundle(&"d".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();

    assert_eq!(
        repo.runtime_update_back_online(computer, now() + Duration::minutes(5))
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_online_report_long_after_a_restart_is_not_its_return(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let update = repo
        .request_runtime_update(computer, &bundle(&"e".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let restarted_at = now();
    assert!(
        repo.record_runtime_update_progress(
            holder,
            update,
            &RuntimeUpdateProgress::Restarted {},
            restarted_at
        )
        .await
        .unwrap()
    );
    assert!(
        repo.finish_runtime_update(holder, update, RuntimeUpdateOutcome::RollbackFailed.into())
            .await
            .unwrap()
    );

    // A reboot days later is an unrelated start, not the end of this downtime.
    assert_eq!(
        repo.runtime_update_back_online(computer, restarted_at + Duration::days(2))
            .await
            .unwrap(),
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_busy_or_incompatible_update_is_recorded_as_such(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    for outcome in [
        RuntimeUpdateOutcome::Busy,
        RuntimeUpdateOutcome::Incompatible,
    ] {
        let update = repo
            .request_runtime_update(computer, &bundle(&"d".repeat(40)), &[microvm])
            .await
            .unwrap()
            .unwrap();
        let holder = Uuid::now_v7();
        repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
            .await
            .unwrap()
            .unwrap();
        assert!(
            repo.finish_runtime_update(holder, update, outcome.into())
                .await
                .unwrap()
        );
        assert_eq!(
            repo.runtime_update_outcome(update).await.unwrap(),
            Some(outcome.into())
        );
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_guest_refusal_is_recorded_with_its_reason(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let update = repo
        .request_runtime_update(computer, &bundle(&"d".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let refused = RuntimeUpdateResult {
        outcome: RuntimeUpdateOutcome::Refused,
        refusal: Some(RuntimeRefusal::NoReadinessReceipt),
    };
    assert!(
        repo.finish_runtime_update(holder, update, refused)
            .await
            .unwrap()
    );
    assert_eq!(
        repo.runtime_update_outcome(update).await.unwrap(),
        Some(refused)
    );
    let stored = sqlx::query_scalar!(
        "SELECT refusal FROM agent_runtime_update WHERE id = $1",
        update
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored.as_deref(), Some("noReadinessReceipt"));

    // A reason is only ever a refusal's.
    let applied_with_reason = sqlx::query!(
        "UPDATE agent_runtime_update SET outcome = 'applied' WHERE id = $1",
        update
    )
    .execute(&pool)
    .await;
    assert!(applied_with_reason.is_err());
}

/// Another running agent computer like `first`, for teammate `n`.
pub(super) async fn another_agent_computer(
    pool: &PgPool,
    first: ComputerId,
    n: u128,
) -> ComputerId {
    let user = Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_1000 + n);
    let email = format!("agent-{n}@agents.macro.invalid");
    sqlx::query!(
        "INSERT INTO macro_user (id, username, email, stripe_customer_id) VALUES ($1, $2, $2, $3)",
        user,
        email,
        format!("cus_agent_{n}"),
    )
    .execute(pool)
    .await
    .unwrap();
    sqlx::query!(
        r#"INSERT INTO "User" (id, email, macro_user_id, "isAgent") VALUES ($1, $2, $3, TRUE)"#,
        format!("macro|{email}"),
        email,
        user,
    )
    .execute(pool)
    .await
    .unwrap();
    let id = ComputerId::new_from_uuid(Uuid::from_u128(
        0x0000_0000_0000_7000_9000_0000_0000_0000 + n,
    ));
    sqlx::query!(
        r#"
        INSERT INTO hosted_runtime (id, team_id, name, size, vcpus, memory_gib, disk_gib,
            catalog_entry, purchase_key, host_id, awake, state, created_by, agent_user_id)
        SELECT $2, team_id, name, size, vcpus, memory_gib, disk_gib, catalog_entry,
               $3, host_id, awake, state, created_by, $4
        FROM hosted_runtime WHERE id = $1
        "#,
        first.as_uuid(),
        id.as_uuid(),
        format!("purchase-{n}"),
        format!("macro|{email}"),
    )
    .execute(pool)
    .await
    .unwrap();
    id
}

/// The default channel `stable` and the named channel `canary`, both
/// rolling `1.1.0`.
async fn channels_rolling(pool: &PgPool) -> crate::pg::PgReleaseChannels {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::{
        ChannelName, ChannelSettings, NewReleaseChannel, RuntimeMajor,
    };
    let channels = crate::pg::PgReleaseChannels::new(pool.clone());
    for (name, is_default) in [("stable", true), ("canary", false)] {
        let name = ChannelName::try_new(name).unwrap();
        channels
            .create(
                NewReleaseChannel {
                    name: name.clone(),
                    major: RuntimeMajor::try_new(1).unwrap(),
                    settings: ChannelSettings {
                        is_default,
                        ..ChannelSettings::default()
                    },
                },
                now(),
            )
            .await
            .unwrap();
        channels
            .set_candidate(&name, &semver::Version::parse("1.1.0").unwrap(), now())
            .await
            .unwrap();
    }
    channels
}

/// `channel`'s rollout of 1.1.0, as a pass that read the channel now plans it.
async fn scope(
    pool: &PgPool,
    channel: &str,
) -> hosted_runtimes_core::release_rollout::RolloutScope {
    let revision = sqlx::query_scalar!(
        "SELECT updated_at FROM release_channel WHERE channel = $1",
        channel
    )
    .fetch_one(pool)
    .await
    .unwrap();
    hosted_runtimes_core::release_rollout::RolloutScope {
        channel: hosted_runtimes_core::release_channel::ChannelName::try_new(channel).unwrap(),
        version: semver::Version::parse("1.1.0").unwrap(),
        revision,
    }
}

/// A start of `computer` in `batch`, planned from its newest attempt of
/// `scope`'s rollout as it is now.
async fn start(
    pool: &PgPool,
    scope: &hosted_runtimes_core::release_rollout::RolloutScope,
    computer: ComputerId,
    batch: u8,
) -> hosted_runtimes_core::release_rollout::RolloutStart {
    let after = sqlx::query_scalar!(
        r#"
        SELECT id FROM agent_runtime_update
        WHERE channel = $1 AND release_version = $2 AND computer_id = $3
        ORDER BY id DESC LIMIT 1
        "#,
        scope.channel.as_str(),
        scope.version.to_string(),
        computer.as_uuid(),
    )
    .fetch_optional(pool)
    .await
    .unwrap();
    hosted_runtimes_core::release_rollout::RolloutStart {
        computer,
        batch,
        bundle: bundle(&"c".repeat(40)),
        after,
    }
}

/// Finish `computer`'s unsettled update with `outcome`, as the update pass
/// does.
async fn settle(
    repo: &PgComputerRepo,
    microvm: HostId,
    computer: ComputerId,
    outcome: RuntimeUpdateOutcome,
) {
    let holder = Uuid::now_v7();
    let claimed = repo
        .claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(claimed.computer, computer);
    assert!(
        repo.finish_runtime_update(holder, claimed.id, outcome.into())
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rollout_starts_follow_the_channel_and_its_limits(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::{ChannelName, PauseReason};
    use hosted_runtimes_core::release_rollout::{RolloutAttempt, RolloutBatch};

    let repo = PgComputerRepo::new(pool.clone());
    let (first, microvm) = running_agent_computer(&pool, &repo).await;
    let second = another_agent_computer(&pool, first, 2).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let release = semver::Version::parse("1.1.0").unwrap();

    // A batch holding its computers takes no new one; one in flight at a
    // time stops the rest.
    assert!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            0,
            4,
            &[start(&pool, &scope(&pool, "stable").await, first, 1).await],
            &[microvm]
        )
        .await
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            2,
            1,
            &[
                start(&pool, &scope(&pool, "stable").await, first, 1).await,
                start(&pool, &scope(&pool, "stable").await, second, 1).await
            ],
            &[microvm]
        )
        .await
        .unwrap(),
        vec![first]
    );
    // A channel rolling another release starts nothing.
    let other_release = hosted_runtimes_core::release_rollout::RolloutScope {
        version: semver::Version::parse("1.2.0").unwrap(),
        ..scope(&pool, "stable").await
    };
    assert!(
        repo.request_rollout_updates(
            &other_release,
            2,
            4,
            &[start(&pool, &other_release, second, 1).await],
            &[microvm]
        )
        .await
        .unwrap()
        .is_empty()
    );
    settle(&repo, microvm, first, RuntimeUpdateOutcome::Busy).await;

    // A retry of a computer the rollout holds is not a new one.
    let retried = repo
        .request_rollout_updates(
            &scope(&pool, "stable").await,
            1,
            4,
            &[start(&pool, &scope(&pool, "stable").await, first, 1).await],
            &[microvm],
        )
        .await
        .unwrap();
    assert_eq!(retried, vec![first]);
    let attempts = repo.rollout_attempts(&stable, &release).await.unwrap();
    assert_eq!(attempts.len(), 2);
    let busy = attempts
        .iter()
        .find(|attempt| attempt.outcome.is_some())
        .unwrap();
    assert_eq!(
        busy,
        &RolloutAttempt {
            id: busy.id,
            computer: first,
            batch: 1,
            outcome: Some(RuntimeUpdateOutcome::Busy),
            finished_at: busy.finished_at,
            fenced_at: None,
            back_online_at: None,
            deferred: false,
            superseded: false,
            before_image: false,
        }
    );
    assert!(busy.finished_at.is_some());
    // The claimed update names its rollout.
    let holder = Uuid::now_v7();
    let claimed = repo
        .claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        claimed.rollout,
        Some(RolloutBatch {
            channel: stable.clone(),
            version: release.clone(),
            batch: 1,
        })
    );
    repo.finish_runtime_update(holder, claimed.id, RuntimeUpdateOutcome::Applied.into())
        .await
        .unwrap();

    // A computer that left the channel no longer fills its batch: with the
    // first pinned elsewhere, the second fits a one-computer batch.
    channels
        .set_computer_channel(first, Some(&ChannelName::try_new("canary").unwrap()))
        .await
        .unwrap();
    // Nor does it start on this channel any more.
    assert!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            9,
            4,
            &[start(&pool, &scope(&pool, "stable").await, first, 1).await],
            &[microvm]
        )
        .await
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            1,
            4,
            &[start(&pool, &scope(&pool, "stable").await, second, 2).await],
            &[microvm]
        )
        .await
        .unwrap(),
        vec![second]
    );
    settle(&repo, microvm, second, RuntimeUpdateOutcome::Applied).await;

    // A paused channel starts nothing, even a retry.
    channels
        .pause(&stable, &PauseReason::try_new("halted").unwrap(), now())
        .await
        .unwrap();
    assert!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            9,
            4,
            &[start(&pool, &scope(&pool, "stable").await, second, 2).await],
            &[microvm]
        )
        .await
        .unwrap()
        .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn rollout_starts_recheck_the_channel_under_their_locks(pool: PgPool) {
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (first, microvm) = running_agent_computer(&pool, &repo).await;
    let second = another_agent_computer(&pool, first, 2).await;
    let _channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let release = semver::Version::parse("1.1.0").unwrap();

    assert_eq!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            1,
            4,
            &[start(&pool, &scope(&pool, "stable").await, first, 1).await],
            &[microvm]
        )
        .await
        .unwrap(),
        vec![first]
    );
    settle(&repo, microvm, first, RuntimeUpdateOutcome::Applied).await;

    // A later update of the computer (here the CLI's) supersedes what the
    // rollout applied.
    assert!(!repo.rollout_attempts(&stable, &release).await.unwrap()[0].superseded);
    repo.request_runtime_update(first, &bundle(&"d".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    settle(&repo, microvm, first, RuntimeUpdateOutcome::Applied).await;
    assert!(repo.rollout_attempts(&stable, &release).await.unwrap()[0].superseded);
    let own = repo
        .computer_rollout_attempts(&stable, &release, first)
        .await
        .unwrap();
    assert_eq!(own.len(), 1);
    assert!(own[0].superseded);
    assert!(
        repo.computer_rollout_attempts(&stable, &release, second)
            .await
            .unwrap()
            .is_empty()
    );

    // A computer being destroyed no longer fills its batch.
    sqlx::query!(
        r#"UPDATE hosted_runtime SET state = jsonb_set(state, '{phase}', '{"phase": "destroying"}') WHERE id = $1"#,
        first.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();
    // Once the default moved to another channel, a computer without a
    // channel no longer starts on this one, whatever the plan read.
    sqlx::query!("UPDATE release_channel SET is_default = FALSE WHERE channel = 'stable'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("UPDATE release_channel SET is_default = TRUE WHERE channel = 'canary'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            1,
            4,
            &[start(&pool, &scope(&pool, "stable").await, second, 1).await],
            &[microvm]
        )
        .await
        .unwrap()
        .is_empty()
    );
    sqlx::query!("UPDATE release_channel SET is_default = FALSE WHERE channel = 'canary'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("UPDATE release_channel SET is_default = TRUE WHERE channel = 'stable'")
        .execute(&pool)
        .await
        .unwrap();
    assert_eq!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            1,
            4,
            &[start(&pool, &scope(&pool, "stable").await, second, 1).await],
            &[microvm]
        )
        .await
        .unwrap(),
        vec![second]
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn channel_computers_say_which_can_update_and_which_are_held(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::ChannelName;
    use hosted_runtimes_core::release_rollout::ChannelComputer;

    let repo = PgComputerRepo::new(pool.clone());
    let (first, microvm) = running_agent_computer(&pool, &repo).await;
    let second = another_agent_computer(&pool, first, 2).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let canary = ChannelName::try_new("canary").unwrap();
    let release = semver::Version::parse("1.1.0").unwrap();
    let sorted = |mut computers: Vec<ChannelComputer>| {
        computers.sort_by_key(|computer| computer.id.as_uuid());
        computers
    };

    channels
        .set_computer_channel(second, Some(&canary))
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE hosted_runtime SET hibernated_at = now() WHERE id = $1",
        second.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        sorted(
            channels
                .channel_computers(&stable, true, &[microvm])
                .await
                .unwrap()
        ),
        vec![ChannelComputer {
            id: first,
            running: None,
            ready: true,
            driven: true,
            held_since: None,
            guest_busy: false,
            daemon_connected: true,
        }]
    );
    assert_eq!(
        channels
            .channel_computers(&canary, false, &[microvm])
            .await
            .unwrap(),
        vec![ChannelComputer {
            id: second,
            running: None,
            ready: false,
            driven: true,
            held_since: None,
            guest_busy: false,
            daemon_connected: true,
        }]
    );

    // Work is pending while a running computer is not on the release; the
    // canary's only computer sleeps, so it has none.
    assert!(
        channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );
    assert!(
        !channels
            .rollout_pending(
                &canary,
                false,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );
    on_release(&pool, first, &release).await;
    assert!(
        !channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );
    // An unsettled update of the rollout is work too.
    repo.request_rollout_updates(
        &scope(&pool, "stable").await,
        1,
        4,
        &[start(&pool, &scope(&pool, "stable").await, first, 1).await],
        &[microvm],
    )
    .await
    .unwrap();
    assert!(
        channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );

    // An update left unsettled 30 minutes past its deadline holds the
    // computer, as does a needs_operator outcome until it is cleared.
    sqlx::query!(
        "UPDATE agent_runtime_update SET deadline_at = now() - interval '31 minutes' WHERE computer_id = $1",
        first.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let stuck = channels
        .channel_computers(&stable, true, &[microvm])
        .await
        .unwrap()[0]
        .held_since;
    assert!(stuck.is_some_and(|since| since < chrono::Utc::now()));
    settle(&repo, microvm, first, RuntimeUpdateOutcome::NeedsOperator).await;
    // Settled as needs_operator, it is still the hold that began when it
    // got stuck.
    let held_since = channels
        .channel_computers(&stable, true, &[microvm])
        .await
        .unwrap()[0]
        .held_since;
    assert_eq!(held_since, stuck);
    // A hold is work for the steady-state check until the channel resumes
    // after it.
    assert!(
        channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );
    assert!(
        !channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                held_since,
                &[microvm]
            )
            .await
            .unwrap()
    );
    sqlx::query!(
        "UPDATE agent_runtime_update SET cleared_at = now() WHERE computer_id = $1",
        first.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();
    assert_eq!(
        channels
            .channel_computers(&stable, true, &[microvm])
            .await
            .unwrap()[0]
            .held_since,
        None
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_computer_skipped_for_the_release_leaves_its_channel_idle(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let release = semver::Version::parse("1.1.0").unwrap();
    // Finished updates of the release, oldest first: how each ended, and
    // whether the control plane deferred it.
    let finished = |n: u128, outcome: &'static str, deferred: bool| {
        let pool = pool.clone();
        async move {
            sqlx::query!(
                r#"
                INSERT INTO agent_runtime_update (id, computer_id, version, digest, outcome,
                    channel, release_version, batch, finished_at, deferred_at)
                VALUES ($1, $2, $3, $4, $5, 'stable', '1.1.0', 1, now(), $6)
                "#,
                Uuid::from_u128(0x0000_0000_0000_7000_8000_0000_0000_0000 + n),
                computer.as_uuid(),
                "c".repeat(40),
                "d".repeat(64),
                outcome,
                deferred.then(chrono::Utc::now),
            )
            .execute(&pool)
            .await
            .unwrap();
        }
    };

    finished(1, "refused", false).await;
    finished(2, "refused", false).await;
    // A refusal the guest never saw (the computer slept) is no try.
    finished(3, "refused", true).await;
    assert!(
        channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );

    finished(4, "refused", false).await;
    assert!(
        !channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );

    // A later busy ends the run of refusals; an incompatible after it skips
    // the computer again.
    finished(5, "busy", false).await;
    assert!(
        channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );
    finished(6, "incompatible", false).await;
    assert!(
        !channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_deferred_refusal_is_marked_on_its_update(pool: PgPool) {
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    channels_rolling(&pool).await;
    repo.request_rollout_updates(
        &scope(&pool, "stable").await,
        1,
        4,
        &[start(&pool, &scope(&pool, "stable").await, computer, 1).await],
        &[microvm],
    )
    .await
    .unwrap();
    let holder = Uuid::now_v7();
    let claimed = repo
        .claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();

    assert!(
        !repo
            .defer_runtime_update(Uuid::now_v7(), claimed.id)
            .await
            .unwrap()
    );
    assert!(repo.defer_runtime_update(holder, claimed.id).await.unwrap());

    let attempts = repo
        .rollout_attempts(
            &ChannelName::try_new("stable").unwrap(),
            &semver::Version::parse("1.1.0").unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(attempts.len(), 1);
    assert_eq!(attempts[0].outcome, Some(RuntimeUpdateOutcome::Refused));
    assert!(attempts[0].deferred);
    assert!(attempts[0].finished_at.is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_stuck_update_that_later_needs_an_operator_stays_one_hold(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let release = semver::Version::parse("1.1.0").unwrap();
    repo.request_rollout_updates(
        &scope(&pool, "stable").await,
        1,
        4,
        &[start(&pool, &scope(&pool, "stable").await, computer, 1).await],
        &[microvm],
    )
    .await
    .unwrap();
    // Unsettled 31 minutes past its deadline: held since a minute ago, which
    // paused the channel; the operator then resumed it.
    sqlx::query!(
        "UPDATE agent_runtime_update SET deadline_at = now() - interval '31 minutes' WHERE computer_id = $1",
        computer.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let stuck = channels
        .channel_computers(&stable, true, &[microvm])
        .await
        .unwrap()[0]
        .held_since;
    let resumed_at = chrono::Utc::now();
    assert!(stuck.is_some_and(|since| since < resumed_at));

    // Settlement gives up on it after the resume: the same incident. The
    // computer is on the release otherwise, so the hold is the only work.
    on_release(&pool, computer, &release).await;
    settle(
        &repo,
        microvm,
        computer,
        RuntimeUpdateOutcome::NeedsOperator,
    )
    .await;

    assert_eq!(
        channels
            .channel_computers(&stable, true, &[microvm])
            .await
            .unwrap()[0]
            .held_since,
        stuck
    );
    assert!(
        !channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                Some(resumed_at),
                &[microvm]
            )
            .await
            .unwrap()
    );
    assert!(
        channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_hold_on_a_computer_outside_the_rollout_is_no_work(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let release = semver::Version::parse("1.1.0").unwrap();
    // On the release already, with a stuck update the CLI recorded: the
    // planner does not count it a member of the rollout, so it never halts.
    on_release(&pool, computer, &release).await;
    repo.request_runtime_update(computer, &bundle(&"c".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    sqlx::query!(
        "UPDATE agent_runtime_update SET deadline_at = now() - interval '31 minutes' WHERE computer_id = $1",
        computer.as_uuid(),
    )
    .execute(&pool)
    .await
    .unwrap();

    assert!(
        !channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm]
            )
            .await
            .unwrap()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_queued_rollout_update_is_claimed_halted_once_its_channel_pauses_or_moves_on(
    pool: PgPool,
) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::{ChannelName, PauseReason};

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let hosts = [microvm];
    let claim = |holder| repo.claim_runtime_update(holder, Duration::minutes(15), &hosts);

    // While its channel rolls its release, a queued update is not halted.
    repo.request_rollout_updates(
        &scope(&pool, "stable").await,
        1,
        4,
        &[start(&pool, &scope(&pool, "stable").await, computer, 1).await],
        &[microvm],
    )
    .await
    .unwrap();
    let rolling = claim(Uuid::now_v7()).await.unwrap().unwrap();
    assert!(!rolling.halted);

    // Paused, the same update (claimed again once its lease lapses) is.
    sqlx::query!(
        "UPDATE agent_runtime_update SET lease_until = now() WHERE id = $1",
        rolling.id
    )
    .execute(&pool)
    .await
    .unwrap();
    channels
        .pause(&stable, &PauseReason::try_new("halted").unwrap(), now())
        .await
        .unwrap();
    let paused = claim(Uuid::now_v7()).await.unwrap().unwrap();
    assert_eq!(paused.id, rolling.id);
    assert!(paused.halted);

    // Unpaused but rolling another release, it still is.
    sqlx::query!(
        "UPDATE agent_runtime_update SET lease_until = now() WHERE id = $1",
        rolling.id
    )
    .execute(&pool)
    .await
    .unwrap();
    channels.unpause(&stable, now()).await.unwrap();
    channels
        .set_candidate(&stable, &semver::Version::parse("1.0.0").unwrap(), now())
        .await
        .unwrap();
    assert!(claim(Uuid::now_v7()).await.unwrap().unwrap().halted);
}

/// Only the hosts a control plane drives claim updates, so only computers on
/// them are requested and driven from here: the local Docker home host has no endpoint
/// yet is driven, and a host no control plane drives gets none.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn updates_follow_the_driven_hosts_whether_or_not_they_have_an_endpoint(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, home) = running_agent_computer(&pool, &repo).await;
    // Registered as the Docker fleet registers its home host.
    sqlx::query!(
        "UPDATE hosted_runtime_host SET endpoint = NULL, server_certificate_pem = NULL WHERE id = $1",
        home.into_inner(),
    )
    .execute(&pool)
    .await
    .unwrap();
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let release = semver::Version::parse("1.1.0").unwrap();
    let elsewhere = HostId::new(Uuid::now_v7());

    assert_eq!(
        repo.request_runtime_update(computer, &bundle(&"c".repeat(40)), &[elsewhere])
            .await
            .unwrap(),
        None
    );
    assert!(
        !channels
            .channel_computers(&stable, true, &[elsewhere])
            .await
            .unwrap()[0]
            .driven
    );
    assert!(
        !channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[elsewhere]
            )
            .await
            .unwrap()
    );
    assert!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            1,
            4,
            &[start(&pool, &scope(&pool, "stable").await, computer, 1).await],
            &[elsewhere]
        )
        .await
        .unwrap()
        .is_empty()
    );

    assert!(
        channels
            .channel_computers(&stable, true, &[home])
            .await
            .unwrap()[0]
            .driven
    );
    assert!(
        channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[home]
            )
            .await
            .unwrap()
    );
    assert_eq!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            1,
            4,
            &[start(&pool, &scope(&pool, "stable").await, computer, 1).await],
            &[home]
        )
        .await
        .unwrap(),
        vec![computer]
    );
    settle(&repo, home, computer, RuntimeUpdateOutcome::Applied).await;
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_queued_rollout_update_is_claimed_halted_once_its_computer_leaves_the_channel(
    pool: PgPool,
) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let canary = ChannelName::try_new("canary").unwrap();
    let hosts = [microvm];
    let claim = |holder| repo.claim_runtime_update(holder, Duration::minutes(15), &hosts);
    let lapse = |id: Uuid| {
        sqlx::query!(
            "UPDATE agent_runtime_update SET lease_until = now() WHERE id = $1",
            id
        )
        .execute(&pool)
    };

    // Pinned to canary, its canary update is queued and not halted.
    channels
        .set_computer_channel(computer, Some(&canary))
        .await
        .unwrap();
    repo.request_rollout_updates(
        &scope(&pool, "canary").await,
        1,
        4,
        &[start(&pool, &scope(&pool, "canary").await, computer, 1).await],
        &[microvm],
    )
    .await
    .unwrap();
    let queued = claim(Uuid::now_v7()).await.unwrap().unwrap();
    assert!(!queued.halted);

    // Repinned to stable before the claim, canary's bundle no longer runs
    // on it, though canary still rolls that release.
    lapse(queued.id).await.unwrap();
    channels
        .set_computer_channel(computer, Some(&ChannelName::try_new("stable").unwrap()))
        .await
        .unwrap();
    assert!(claim(Uuid::now_v7()).await.unwrap().unwrap().halted);

    // Unpinned, it follows the default: halted while stable is the default,
    // not once canary is.
    lapse(queued.id).await.unwrap();
    channels.set_computer_channel(computer, None).await.unwrap();
    assert!(claim(Uuid::now_v7()).await.unwrap().unwrap().halted);
    lapse(queued.id).await.unwrap();
    sqlx::query!("UPDATE release_channel SET is_default = FALSE WHERE channel = 'stable'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("UPDATE release_channel SET is_default = TRUE WHERE channel = 'canary'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(!claim(Uuid::now_v7()).await.unwrap().unwrap().halted);

    // And the default moving away again halts it.
    lapse(queued.id).await.unwrap();
    sqlx::query!("UPDATE release_channel SET is_default = FALSE WHERE channel = 'canary'")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query!("UPDATE release_channel SET is_default = TRUE WHERE channel = 'stable'")
        .execute(&pool)
        .await
        .unwrap();
    assert!(claim(Uuid::now_v7()).await.unwrap().unwrap().halted);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_rollout_planned_before_the_channel_changed_starts_nothing(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::{BatchPlan, ChannelName, ChannelSettings};

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    // A pass plans with the channel as it reads it.
    let planned = scope(&pool, "stable").await;

    // The operator makes its batches smaller meanwhile.
    let read = channels.get(&stable).await.unwrap().unwrap().settings;
    channels
        .update_settings(
            &stable,
            &read,
            &ChannelSettings {
                batches: BatchPlan::try_new(vec![1, 100]).unwrap(),
                is_default: true,
                ..ChannelSettings::default()
            },
            now() + Duration::minutes(1),
        )
        .await
        .unwrap();
    assert!(
        repo.request_rollout_updates(
            &planned,
            1,
            4,
            &[start(&pool, &planned, computer, 1).await],
            &[microvm]
        )
        .await
        .unwrap()
        .is_empty()
    );
    // The next pass reads it again and starts.
    assert_eq!(
        repo.request_rollout_updates(
            &scope(&pool, "stable").await,
            1,
            4,
            &[start(&pool, &scope(&pool, "stable").await, computer, 1).await],
            &[microvm]
        )
        .await
        .unwrap(),
        vec![computer]
    );
}

/// The bundle these tests publish as `release`.
fn release_bundle(
    release: &semver::Version,
) -> hosted_runtimes_core::runtime_update::BundleIdentity {
    hosted_runtimes_core::runtime_update::BundleIdentity {
        commit: format!(
            "{:0>40}",
            format!("{}{}{}", release.major, release.minor, release.patch)
        ),
        digest: "b".repeat(64),
    }
}

/// Record `computer` as running `release`'s bundle, as an applied update of
/// it does.
async fn on_release(pool: &PgPool, computer: ComputerId, release: &semver::Version) {
    let bundle = release_bundle(release);
    sqlx::query!(
        r#"
        UPDATE hosted_runtime
        SET runtime_version = $2, runtime_bundle = $3, runtime_digest = $4
        WHERE id = $1
        "#,
        computer.as_uuid(),
        release.to_string(),
        bundle.commit,
        bundle.digest,
    )
    .execute(pool)
    .await
    .unwrap();
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn no_rollout_update_is_claimed_while_its_channels_pass_holds_the_lock(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let rollout = scope(&pool, "stable").await;
    repo.request_rollout_updates(
        &rollout,
        1,
        4,
        &[start(&pool, &rollout, computer, 1).await],
        &[microvm],
    )
    .await
    .unwrap();

    // One pass at a time: a second holder is refused.
    let pass = channels.lock_rollout(&stable).await.unwrap().unwrap();
    assert!(channels.lock_rollout(&stable).await.unwrap().is_none());
    // Another channel's lock is its own.
    let canary = ChannelName::try_new("canary").unwrap();
    assert!(channels.lock_rollout(&canary).await.unwrap().is_some());

    // While the pass runs, its channel's update is not claimed.
    assert!(
        repo.claim_runtime_update(Uuid::now_v7(), Duration::minutes(15), &[microvm])
            .await
            .unwrap()
            .is_none()
    );
    // Once it ends (here dropped, as a failed pass's guard is), it is.
    drop(pass);
    let claimed = repo
        .claim_runtime_update(Uuid::now_v7(), Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert!(!claimed.halted);
    assert!(channels.lock_rollout(&stable).await.unwrap().is_some());
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_applied_update_records_what_the_computer_runs_as_it_finishes(pool: PgPool) {
    use hosted_runtimes_core::ports::{ComputerRepo, ReleaseChannels};
    use hosted_runtimes_core::release_channel::{ChannelName, PauseReason};

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let marker = || async {
        sqlx::query_scalar!(
            "SELECT runtime_version FROM hosted_runtime WHERE id = $1",
            computer.as_uuid()
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };

    // B (1.1.0) applies after the channel paused; the operator has already
    // rolled it back to A (1.0.0). What runs is B, recorded with B's outcome.
    on_release(&pool, computer, &semver::Version::parse("1.0.0").unwrap()).await;
    let rollout = scope(&pool, "stable").await;
    repo.request_rollout_updates(
        &rollout,
        1,
        4,
        &[start(&pool, &rollout, computer, 1).await],
        &[microvm],
    )
    .await
    .unwrap();
    let holder = Uuid::now_v7();
    let claimed = repo
        .claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    channels
        .pause(
            &stable,
            &PauseReason::try_new("rolling back").unwrap(),
            now(),
        )
        .await
        .unwrap();
    channels
        .set_candidate(&stable, &semver::Version::parse("1.0.0").unwrap(), now())
        .await
        .unwrap();
    assert!(
        repo.finish_runtime_update(holder, claimed.id, RuntimeUpdateOutcome::Applied.into())
            .await
            .unwrap()
    );
    assert_eq!(marker().await.as_deref(), Some("1.1.0"));

    // An outcome that changes nothing leaves it.
    repo.request_runtime_update(computer, &bundle(&"d".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    settle(&repo, microvm, computer, RuntimeUpdateOutcome::Busy).await;
    assert_eq!(marker().await.as_deref(), Some("1.1.0"));

    // The CLI's bundle is no release.
    repo.request_runtime_update(computer, &bundle(&"e".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    settle(&repo, microvm, computer, RuntimeUpdateOutcome::Applied).await;
    assert_eq!(marker().await, None);

    // A new image boots its own runtime; the same image keeps the release.
    on_release(&pool, computer, &semver::Version::parse("1.1.0").unwrap()).await;
    let image = sqlx::query_scalar!(
        "SELECT image FROM hosted_runtime WHERE id = $1",
        computer.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    if let Some(image) = image {
        repo.record_image(
            computer,
            &hosted_runtimes_core::image::GuestImage::try_new(&image).unwrap(),
        )
        .await
        .unwrap();
        assert_eq!(marker().await.as_deref(), Some("1.1.0"));
    }
    repo.record_image(
        computer,
        &hosted_runtimes_core::image::GuestImage::try_new("macro-box-agent/2099-01-01").unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(marker().await, None);
}

/// One computer's attempts of a rollout, read both ways, oldest first.
async fn own_attempts(
    repo: &PgComputerRepo,
    rollout: &hosted_runtimes_core::release_rollout::RolloutScope,
    computer: ComputerId,
) -> Vec<hosted_runtimes_core::release_rollout::RolloutAttempt> {
    let mut own = repo
        .computer_rollout_attempts(&rollout.channel, &rollout.version, computer)
        .await
        .unwrap();
    own.sort_by_key(|attempt| attempt.id);
    let mut all = repo
        .rollout_attempts(&rollout.channel, &rollout.version)
        .await
        .unwrap();
    all.retain(|attempt| attempt.computer == computer);
    all.sort_by_key(|attempt| attempt.id);
    assert_eq!(own, all);
    own
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn refusals_before_a_new_image_no_longer_skip_the_computer(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    channels_rolling(&pool).await;
    let rollout = scope(&pool, "stable").await;
    for _ in 0..hosted_runtimes_core::release_rollout::MAX_GUEST_REFUSALS {
        repo.request_rollout_updates(
            &rollout,
            1,
            4,
            &[start(&pool, &rollout, computer, 1).await],
            &[microvm],
        )
        .await
        .unwrap();
        settle(&repo, microvm, computer, RuntimeUpdateOutcome::Refused).await;
    }
    let refused = own_attempts(&repo, &rollout, computer).await;
    let mut own: Vec<&hosted_runtimes_core::release_rollout::RolloutAttempt> =
        refused.iter().collect();
    own.sort_by_key(|attempt| attempt.id);
    assert_eq!(
        hosted_runtimes_core::release_rollout::exclusion(&own),
        Some(hosted_runtimes_core::release_rollout::Exclusion::Refused)
    );

    // The same image again changes nothing; a new one boots its own runtime.
    let image = sqlx::query_scalar!(
        "SELECT image FROM hosted_runtime WHERE id = $1",
        computer.as_uuid()
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    if let Some(image) = image {
        repo.record_image(
            computer,
            &hosted_runtimes_core::image::GuestImage::try_new(&image).unwrap(),
        )
        .await
        .unwrap();
        assert!(
            own_attempts(&repo, &rollout, computer)
                .await
                .iter()
                .all(|attempt| !attempt.before_image)
        );
    }
    repo.record_image(
        computer,
        &hosted_runtimes_core::image::GuestImage::try_new("macro-box-agent/2099-01-01").unwrap(),
    )
    .await
    .unwrap();
    let reimaged = own_attempts(&repo, &rollout, computer).await;
    assert!(reimaged.iter().all(|attempt| attempt.before_image));
    let mut own: Vec<&hosted_runtimes_core::release_rollout::RolloutAttempt> =
        reimaged.iter().collect();
    own.sort_by_key(|attempt| attempt.id);
    assert_eq!(hosted_runtimes_core::release_rollout::exclusion(&own), None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_retry_planned_from_an_older_attempt_is_not_started(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    channels_rolling(&pool).await;
    let rollout = scope(&pool, "stable").await;
    repo.request_rollout_updates(
        &rollout,
        1,
        4,
        &[start(&pool, &rollout, computer, 1).await],
        &[microvm],
    )
    .await
    .unwrap();
    settle(&repo, microvm, computer, RuntimeUpdateOutcome::Busy).await;
    // A pass plans its retry from the busy attempt...
    let planned = start(&pool, &rollout, computer, 1).await;
    // ...while another pass retries it and the guest says it is
    // incompatible: the first pass's retry is stale and starts nothing.
    repo.request_rollout_updates(&rollout, 1, 4, std::slice::from_ref(&planned), &[microvm])
        .await
        .unwrap();
    settle(&repo, microvm, computer, RuntimeUpdateOutcome::Incompatible).await;
    assert!(
        repo.request_rollout_updates(&rollout, 1, 4, &[planned], &[microvm])
            .await
            .unwrap()
            .is_empty()
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn finishing_an_update_and_starting_the_next_never_deadlock(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    // Both take the computer's row before the one-unsettled-request entry,
    // so whichever waits, waits on the other's commit, not in a cycle.
    let hosts = [microvm];
    for round in 0..20_u8 {
        let to = format!("{round:0>40}");
        repo.request_runtime_update(computer, &bundle(&to), &[microvm])
            .await
            .unwrap()
            .unwrap();
        let holder = Uuid::now_v7();
        let claimed = repo
            .claim_runtime_update(holder, Duration::minutes(15), &[microvm])
            .await
            .unwrap()
            .unwrap();
        let next = bundle(&format!("{:f>40}", round));
        let (finished, started) = tokio::join!(
            repo.finish_runtime_update(holder, claimed.id, RuntimeUpdateOutcome::Applied.into()),
            repo.request_runtime_update(computer, &next, &hosts),
        );
        assert!(finished.unwrap(), "round {round}");
        // The next starts only once the first settled; either way, no error.
        if let Some(id) = started.unwrap() {
            sqlx::query!(
                "UPDATE agent_runtime_update SET outcome = 'refused', source_url = NULL, finished_at = now() WHERE id = $1",
                id
            )
            .execute(&pool)
            .await
            .unwrap();
        }
    }
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn what_a_computer_runs_is_forgotten_only_under_the_updates_lease(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    on_release(&pool, computer, &semver::Version::parse("1.0.0").unwrap()).await;
    let id = repo
        .request_runtime_update(computer, &bundle(&"c".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let marker = || async {
        sqlx::query_scalar!(
            "SELECT runtime_version FROM hosted_runtime WHERE id = $1",
            computer.as_uuid()
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };

    assert!(
        !repo
            .forget_runtime_version(Uuid::now_v7(), id)
            .await
            .unwrap()
    );
    assert_eq!(marker().await.as_deref(), Some("1.0.0"));
    assert!(repo.forget_runtime_version(holder, id).await.unwrap());
    assert_eq!(marker().await, None);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_claim_after_a_pass_halted_the_channel_sees_the_halt(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::{ChannelName, PauseReason};

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let rollout = scope(&pool, "stable").await;
    repo.request_rollout_updates(
        &rollout,
        1,
        4,
        &[start(&pool, &rollout, computer, 1).await],
        &[microvm],
    )
    .await
    .unwrap();

    // A pass takes the lock, halts the channel, and ends.
    let pass = channels.lock_rollout(&stable).await.unwrap().unwrap();
    let read = channels.get(&stable).await.unwrap().unwrap();
    assert!(
        repo.claim_runtime_update(Uuid::now_v7(), Duration::minutes(15), &[microvm])
            .await
            .unwrap()
            .is_none()
    );
    assert!(
        channels
            .halt(&read, &PauseReason::try_new("rolled back").unwrap(), now())
            .await
            .unwrap()
    );
    drop(pass);

    // The claim reads the channel after taking the lock: halted.
    let claimed = repo
        .claim_runtime_update(Uuid::now_v7(), Duration::minutes(15), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert!(claimed.halted);
}

/// A computer's guest is busy while a runtime command it was sent has no
/// outcome and its deadline has not passed; other commands don't count.
#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn channel_computers_say_whose_guest_runs_a_runtime_command(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let busy = || async {
        channels
            .channel_computers(&stable, true, &[microvm])
            .await
            .unwrap()[0]
            .guest_busy
    };
    let send = |capability: &'static str, deadline_ms: i64| {
        let pool = pool.clone();
        async move {
            let id = Uuid::now_v7();
            sqlx::query!(
                "INSERT INTO hosted_runtime_guest_command (id, computer_id, capability, deadline_ms)
                 VALUES ($1, $2, $3, $4)",
                id,
                computer.as_uuid(),
                capability,
                deadline_ms,
            )
            .execute(&pool)
            .await
            .unwrap();
            id
        }
    };

    assert!(!busy().await);
    // Not a runtime command.
    send("agentDeliver", 60_000).await;
    assert!(!busy().await);
    // A runtime command whose deadline passed with no outcome: lost.
    send("runtimeInstall", 0).await;
    assert!(!busy().await);

    let install = send("runtimeInstall", 900_000).await;
    assert!(busy().await);
    sqlx::query!(
        r#"UPDATE hosted_runtime_guest_command
           SET outcome = '{"area": "runtime"}', outcome_at = now() WHERE id = $1"#,
        install,
    )
    .execute(&pool)
    .await
    .unwrap();
    assert!(!busy().await);

    send("runtimeUpdate", 900_000).await;
    assert!(busy().await);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_update_its_guest_never_started_is_abandoned_and_frees_its_computer(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let to = "c".repeat(40);
    sqlx::query!(
        "UPDATE hosted_runtime SET runtime_bundle = $2, runtime_digest = $3 WHERE id = $1",
        computer.as_uuid(),
        "a".repeat(40),
        "d".repeat(64),
    )
    .execute(&pool)
    .await
    .unwrap();
    let id = repo
        .request_runtime_update(computer, &bundle(&to), &[microvm])
        .await
        .unwrap()
        .unwrap();
    // A lease holds it, as one whose guest is unreachable keeps renewing.
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(21), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        repo.apply(computer, Event::PowerOff, now()).await.unwrap(),
        Some(Applied::Rejected(Rejected::RuntimeUpdateInProgress))
    ));

    assert_eq!(
        repo.abandon_runtime_update(id).await.unwrap(),
        RuntimeUpdateAbandoned::Abandoned
    );

    let row = sqlx::query!(
        r#"SELECT outcome, finished_at IS NOT NULL AS "finished!", lease_holder, source_url
           FROM agent_runtime_update WHERE id = $1"#,
        id,
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(row.outcome.as_deref(), Some("abandoned"));
    assert!(row.finished);
    assert_eq!((row.lease_holder, row.source_url), (None, None));
    // The lease may have sent it to the guest: what the computer runs is
    // unknown.
    let running = sqlx::query!(
        "SELECT runtime_bundle, runtime_digest FROM hosted_runtime WHERE id = $1",
        computer.as_uuid(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(
        (running.runtime_bundle, running.runtime_digest),
        (None, None)
    );
    // The holder's late stamps and outcome are ignored.
    assert!(
        !repo
            .record_runtime_update_progress(holder, id, &RuntimeUpdateProgress::Fenced {}, now())
            .await
            .unwrap()
    );
    assert!(
        !repo
            .finish_runtime_update(holder, id, RuntimeUpdateOutcome::Applied.into())
            .await
            .unwrap()
    );
    assert_eq!(
        repo.runtime_update_outcome(id).await.unwrap(),
        Some(RuntimeUpdateOutcome::Abandoned.into())
    );
    assert_eq!(
        repo.abandon_runtime_update(id).await.unwrap(),
        RuntimeUpdateAbandoned::Abandoned
    );
    // It no longer holds the computer.
    assert!(!matches!(
        repo.apply(computer, Event::PowerOff, now()).await.unwrap(),
        Some(Applied::Rejected(Rejected::RuntimeUpdateInProgress))
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_update_its_guest_started_or_that_ended_is_not_abandoned(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let id = repo
        .request_runtime_update(computer, &bundle(&"c".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let holder = Uuid::now_v7();
    repo.claim_runtime_update(holder, Duration::minutes(21), &[microvm])
        .await
        .unwrap()
        .unwrap();
    assert!(
        repo.record_runtime_update_progress(holder, id, &RuntimeUpdateProgress::Fenced {}, now())
            .await
            .unwrap()
    );

    assert_eq!(
        repo.abandon_runtime_update(id).await.unwrap(),
        RuntimeUpdateAbandoned::Started
    );
    assert_eq!(repo.runtime_update_outcome(id).await.unwrap(), None);

    assert!(
        repo.finish_runtime_update(holder, id, RuntimeUpdateOutcome::RolledBack.into())
            .await
            .unwrap()
    );
    assert_eq!(
        repo.abandon_runtime_update(id).await.unwrap(),
        RuntimeUpdateAbandoned::Settled(RuntimeUpdateOutcome::RolledBack)
    );
    assert_eq!(
        repo.abandon_runtime_update(Uuid::now_v7()).await.unwrap(),
        RuntimeUpdateAbandoned::NotFound
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn only_a_needs_operator_update_has_a_hold_to_clear_and_clearing_it_frees_its_computer(
    pool: PgPool,
) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let id = repo
        .request_runtime_update(computer, &bundle(&"c".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    let cleared_at = || async {
        sqlx::query_scalar!(
            "SELECT cleared_at FROM agent_runtime_update WHERE id = $1",
            id
        )
        .fetch_one(&pool)
        .await
        .unwrap()
    };

    // Pending: nothing to clear.
    assert_eq!(
        repo.clear_runtime_update_hold(id).await.unwrap(),
        RuntimeUpdateHoldCleared::NotHeld(None)
    );
    settle(
        &repo,
        microvm,
        computer,
        RuntimeUpdateOutcome::NeedsOperator,
    )
    .await;
    assert!(cleared_at().await.is_none());

    assert_eq!(
        repo.clear_runtime_update_hold(id).await.unwrap(),
        RuntimeUpdateHoldCleared::Cleared
    );
    let first = cleared_at().await;
    assert!(first.is_some());
    // Again: still cleared, at the first time.
    assert_eq!(
        repo.clear_runtime_update_hold(id).await.unwrap(),
        RuntimeUpdateHoldCleared::Cleared
    );
    assert_eq!(cleared_at().await, first);
    // Cleared, it no longer holds its computer: a new update can be asked.
    assert!(
        repo.request_runtime_update(computer, &bundle(&"d".repeat(40)), &[microvm])
            .await
            .unwrap()
            .is_some()
    );
    assert_eq!(
        repo.clear_runtime_update_hold(Uuid::now_v7())
            .await
            .unwrap(),
        RuntimeUpdateHoldCleared::NotFound
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_update_that_ended_another_way_has_no_hold_to_clear(pool: PgPool) {
    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let id = repo
        .request_runtime_update(computer, &bundle(&"c".repeat(40)), &[microvm])
        .await
        .unwrap()
        .unwrap();
    settle(&repo, microvm, computer, RuntimeUpdateOutcome::Applied).await;

    assert_eq!(
        repo.clear_runtime_update_hold(id).await.unwrap(),
        RuntimeUpdateHoldCleared::NotHeld(Some(RuntimeUpdateOutcome::Applied))
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn channel_computers_say_whose_daemon_is_connected(pool: PgPool) {
    use hosted_runtimes_core::ports::ReleaseChannels;
    use hosted_runtimes_core::release_channel::ChannelName;

    let repo = PgComputerRepo::new(pool.clone());
    let (computer, microvm) = running_agent_computer(&pool, &repo).await;
    let channels = channels_rolling(&pool).await;
    let stable = ChannelName::try_new("stable").unwrap();
    let connected = || async {
        channels
            .channel_computers(&stable, true, &[microvm])
            .await
            .unwrap()[0]
            .daemon_connected
    };

    let release = semver::Version::parse("1.1.0").unwrap();
    let pending = || async {
        channels
            .rollout_pending(
                &stable,
                true,
                &release,
                &release_bundle(&release),
                None,
                &[microvm],
            )
            .await
            .unwrap()
    };

    // Off the release: pending only while its daemon is connected.
    assert!(connected().await);
    assert!(pending().await);
    changed(&repo, computer, Event::GuestDisconnected, now()).await;
    assert!(!connected().await);
    assert!(!pending().await);
    changed(&repo, computer, Event::MacrodConnected, now()).await;
    assert!(connected().await);
    assert!(pending().await);
}
