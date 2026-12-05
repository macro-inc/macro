use semver::Version;

use super::*;
use crate::pg::PgReleaseChannels;
use hosted_runtimes_core::ports::ReleaseChannels;
use hosted_runtimes_core::release_channel::{
    BatchPlan, ChannelName, ChannelPause, ChannelSettings, MaxUnavailableMs, NewReleaseChannel,
    PauseReason, ReleaseChannel, ReleaseChannelError, RuntimeMajor,
};

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_channel_is_created_promoted_and_edited(pool: PgPool) {
    let channels = PgReleaseChannels::new(pool);
    let stable = ChannelName::try_new("stable").unwrap();
    assert!(channels.list().await.unwrap().is_empty());
    assert_eq!(channels.default_channel().await.unwrap(), None);

    let created = channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings {
                    follow_newest: false,
                    batches: BatchPlan::try_new(vec![1, 10, 50, 100]).unwrap(),
                    pause_on_rollback: true,
                    max_unavailable: Some(MaxUnavailableMs::try_new(90_000).unwrap()),
                    is_default: true,
                },
            },
            now(),
        )
        .await
        .unwrap();
    assert_eq!(
        created,
        ReleaseChannel {
            name: stable.clone(),
            major: RuntimeMajor::try_new(1).unwrap(),
            target: None,
            candidate: None,
            settings: ChannelSettings {
                follow_newest: false,
                batches: BatchPlan::try_new(vec![1, 10, 50, 100]).unwrap(),
                pause_on_rollback: true,
                max_unavailable: Some(MaxUnavailableMs::try_new(90_000).unwrap()),
                is_default: true,
            },
            pause: None,
            resumed_at: None,
            set_at: now(),
            updated_at: now(),
        }
    );
    assert_eq!(channels.get(&stable).await.unwrap(), Some(created.clone()));
    assert_eq!(channels.default_channel().await.unwrap(), Some(created));

    // A release of another major is refused; one of the channel's major,
    // prerelease or not, becomes the candidate.
    let refused = channels
        .set_candidate(&stable, &Version::parse("2.0.0").unwrap(), now())
        .await;
    assert!(matches!(
        refused,
        Err(ReleaseChannelError::WrongMajor { .. })
    ));
    let later = now() + Duration::minutes(5);
    let candidate = channels
        .set_candidate(&stable, &Version::parse("1.4.0-rc.1").unwrap(), later)
        .await
        .unwrap();
    assert_eq!(
        candidate.candidate,
        Some(Version::parse("1.4.0-rc.1").unwrap())
    );
    assert_eq!(candidate.target, None);
    assert_eq!(candidate.set_at, now());
    assert_eq!(candidate.updated_at, later);

    // Promotion moves only the candidate it names.
    let promoted_at = now() + Duration::minutes(10);
    assert!(
        !channels
            .promote_candidate(&candidate, &Version::parse("1.3.0").unwrap(), promoted_at)
            .await
            .unwrap()
    );
    assert!(
        channels
            .promote_candidate(
                &candidate,
                &Version::parse("1.4.0-rc.1").unwrap(),
                promoted_at
            )
            .await
            .unwrap()
    );
    let promoted = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(promoted.target, Some(Version::parse("1.4.0-rc.1").unwrap()));
    assert_eq!(promoted.candidate, None);
    assert_eq!(promoted.set_at, promoted_at);
    assert!(
        !channels
            .promote_candidate(
                &candidate,
                &Version::parse("1.4.0-rc.1").unwrap(),
                promoted_at
            )
            .await
            .unwrap(),
        "a promoted candidate is promoted once"
    );

    let read = channels.get(&stable).await.unwrap().unwrap().settings;
    let edited = channels
        .update_settings(
            &stable,
            &read,
            &ChannelSettings {
                follow_newest: true,
                batches: BatchPlan::all_at_once(),
                pause_on_rollback: false,
                max_unavailable: None,
                is_default: false,
            },
            promoted_at,
        )
        .await
        .unwrap();
    assert_eq!(
        edited.settings,
        ChannelSettings {
            follow_newest: true,
            batches: BatchPlan::all_at_once(),
            pause_on_rollback: false,
            max_unavailable: None,
            is_default: false,
        }
    );
    assert_eq!(edited.target, Some(Version::parse("1.4.0-rc.1").unwrap()));
    assert_eq!(channels.default_channel().await.unwrap(), None);

    let missing = ChannelName::try_new("missing").unwrap();
    assert!(matches!(
        channels
            .update_settings(
                &missing,
                &ChannelSettings::default(),
                &ChannelSettings::default(),
                now()
            )
            .await,
        Err(ReleaseChannelError::NotFound(name)) if name == missing
    ));
    assert!(matches!(
        channels
            .promote_candidate(
                &ReleaseChannel {
                    name: missing.clone(),
                    ..candidate.clone()
                },
                &Version::parse("1.0.0").unwrap(),
                now()
            )
            .await,
        Err(ReleaseChannelError::NotFound(name)) if name == missing
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn names_are_unique_and_only_one_channel_is_the_default(pool: PgPool) {
    let channels = PgReleaseChannels::new(pool);
    let stable = ChannelName::try_new("stable").unwrap();
    let canary = ChannelName::try_new("canary").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings {
                    is_default: true,
                    ..ChannelSettings::default()
                },
            },
            now(),
        )
        .await
        .unwrap();

    assert!(matches!(
        channels
            .create(
                NewReleaseChannel {
                    name: stable.clone(),
                    major: RuntimeMajor::try_new(2).unwrap(),
                    settings: ChannelSettings::default(),
                },
                now(),
            )
            .await,
        Err(ReleaseChannelError::Exists(name)) if name == stable
    ));
    assert!(matches!(
        channels
            .create(
                NewReleaseChannel {
                    name: canary.clone(),
                    major: RuntimeMajor::try_new(1).unwrap(),
                    settings: ChannelSettings {
                        is_default: true,
                        ..ChannelSettings::default()
                    },
                },
                now(),
            )
            .await,
        Err(ReleaseChannelError::DefaultTaken)
    ));
    channels
        .create(
            NewReleaseChannel {
                name: canary.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings::default(),
            },
            now(),
        )
        .await
        .unwrap();
    assert!(matches!(
        channels
            .update_settings(
                &canary,
                &ChannelSettings::default(),
                &ChannelSettings {
                    is_default: true,
                    ..ChannelSettings::default()
                },
                now(),
            )
            .await,
        Err(ReleaseChannelError::DefaultTaken)
    ));

    let names: Vec<ChannelName> = channels
        .list()
        .await
        .unwrap()
        .into_iter()
        .map(|channel| channel.name)
        .collect();
    assert_eq!(names, vec![canary, stable]);
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_pause_keeps_its_first_reason_and_pages_once(pool: PgPool) {
    let channels = PgReleaseChannels::new(pool);
    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings::default(),
            },
            now(),
        )
        .await
        .unwrap();
    assert!(
        !channels
            .mark_pause_notified(&stable, now(), now())
            .await
            .unwrap()
    );
    assert!(!channels.unpause(&stable, now()).await.unwrap());

    let first = now() + Duration::minutes(1);
    let second = now() + Duration::minutes(2);
    let rolled_back = PauseReason::try_new("an update rolled back").unwrap();
    assert!(channels.pause(&stable, &rolled_back, first).await.unwrap());
    assert!(
        !channels
            .pause(&stable, &PauseReason::try_new("again").unwrap(), second)
            .await
            .unwrap()
    );
    assert!(
        channels
            .mark_pause_notified(&stable, first, second)
            .await
            .unwrap()
    );
    assert!(
        !channels
            .mark_pause_notified(&stable, first, second)
            .await
            .unwrap()
    );
    assert_eq!(
        channels.get(&stable).await.unwrap().unwrap().pause,
        Some(ChannelPause {
            at: first,
            reason: rolled_back.clone(),
            notified_at: Some(second),
        })
    );

    // Unpausing clears the page too, so the next pause pages again.
    assert!(channels.unpause(&stable, second).await.unwrap());
    let resumed = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(resumed.pause, None);
    assert_eq!(resumed.resumed_at, Some(second));
    assert!(channels.pause(&stable, &rolled_back, second).await.unwrap());
    assert!(
        channels
            .mark_pause_notified(&stable, second, second)
            .await
            .unwrap()
    );

    let missing = ChannelName::try_new("missing").unwrap();
    assert!(matches!(
        channels.pause(&missing, &rolled_back, now()).await,
        Err(ReleaseChannelError::NotFound(name)) if name == missing
    ));
    assert!(matches!(
        channels.mark_pause_notified(&missing, now(), now()).await,
        Err(ReleaseChannelError::NotFound(name)) if name == missing
    ));
    assert!(matches!(
        channels.unpause(&missing, now()).await,
        Err(ReleaseChannelError::NotFound(name)) if name == missing
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_page_names_the_pause_it_was_about(pool: PgPool) {
    let channels = PgReleaseChannels::new(pool);
    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings::default(),
            },
            now(),
        )
        .await
        .unwrap();
    let first = now() + Duration::minutes(1);
    let second = now() + Duration::minutes(2);
    let paging = now() + Duration::minutes(3);
    let rolled_back = PauseReason::try_new("an update rolled back").unwrap();
    channels.pause(&stable, &rolled_back, first).await.unwrap();

    // The operator reads the first pause; meanwhile someone unpauses and the
    // channel is paused again.
    let read = channels.get(&stable).await.unwrap().unwrap().pause.unwrap();
    channels.unpause(&stable, second).await.unwrap();
    channels.pause(&stable, &rolled_back, second).await.unwrap();

    assert!(
        !channels
            .mark_pause_notified(&stable, read.at, paging)
            .await
            .unwrap(),
        "the page was about a pause that ended"
    );
    assert_eq!(
        channels.get(&stable).await.unwrap().unwrap().pause,
        Some(ChannelPause {
            at: second,
            reason: rolled_back,
            notified_at: None,
        })
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_version_with_build_metadata_is_refused(pool: PgPool) {
    let channels = PgReleaseChannels::new(pool);
    let stable = ChannelName::try_new("stable").unwrap();
    let created = channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings::default(),
            },
            now(),
        )
        .await
        .unwrap();

    assert!(matches!(
        channels
            .set_candidate(&stable, &Version::parse("1.2.0+build.5").unwrap(), now())
            .await,
        Err(ReleaseChannelError::BuildMetadata(version)) if version.to_string() == "1.2.0+build.5"
    ));
    assert!(matches!(
        channels
            .promote_candidate(&created, &Version::parse("1.2.0+build.5").unwrap(), now())
            .await,
        Err(ReleaseChannelError::BuildMetadata(_))
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_computer_is_pinned_to_a_channel_and_records_its_runtime(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone());
    host(&repo, "channel-host", 32, 0, 2).await;
    let computer = bought(&repo, 1).await.id;
    let channels = PgReleaseChannels::new(pool.clone());
    let canary = ChannelName::try_new("canary").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: canary.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings::default(),
            },
            now(),
        )
        .await
        .unwrap();

    assert_eq!(
        channels
            .set_computer_channel(computer, Some(&canary))
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        channels.set_computer_channel(computer, None).await.unwrap(),
        Some(canary.clone())
    );
    let missing = ChannelName::try_new("missing").unwrap();
    assert!(matches!(
        channels.set_computer_channel(computer, Some(&missing)).await,
        Err(ReleaseChannelError::NotFound(name)) if name == missing
    ));
    channels
        .set_computer_channel(computer, Some(&canary))
        .await
        .unwrap();
    sqlx::query!(
        "UPDATE hosted_runtime SET runtime_version = '1.4.0' WHERE id = $1",
        computer.as_uuid()
    )
    .execute(&pool)
    .await
    .unwrap();
    let stored = sqlx::query!(
        "SELECT runtime_channel, runtime_version FROM hosted_runtime WHERE id = $1",
        computer.as_uuid(),
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stored.runtime_channel.as_deref(), Some("canary"));
    assert_eq!(stored.runtime_version.as_deref(), Some("1.4.0"));

    let unknown = ComputerId::new_from_uuid(Uuid::from_u128(99));
    assert!(matches!(
        channels.set_computer_channel(unknown, Some(&canary)).await,
        Err(ReleaseChannelError::UnknownComputer(id)) if id == unknown
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_rollout_pass_writes_only_while_the_channel_is_as_it_read_it(pool: PgPool) {
    let channels = PgReleaseChannels::new(pool);
    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings::default(),
            },
            now(),
        )
        .await
        .unwrap();
    let candidate = Version::parse("1.2.0").unwrap();
    let rollback = Version::parse("1.0.0").unwrap();
    let read = channels
        .set_candidate(&stable, &candidate, now())
        .await
        .unwrap();

    // The operator pauses it and sets a rollback candidate after the read.
    let paused_at = now() + Duration::minutes(1);
    let reason = PauseReason::try_new("rolling back").unwrap();
    assert!(channels.pause(&stable, &reason, paused_at).await.unwrap());
    channels
        .set_candidate(&stable, &rollback, paused_at)
        .await
        .unwrap();
    let operators = channels.get(&stable).await.unwrap().unwrap();

    // The pass's writes from its read change nothing.
    let later = now() + Duration::minutes(2);
    assert!(
        !channels
            .halt(&read, &PauseReason::try_new("stale").unwrap(), later)
            .await
            .unwrap()
    );
    assert!(
        !channels
            .promote_candidate(&read, &candidate, later)
            .await
            .unwrap()
    );
    assert_eq!(channels.get(&stable).await.unwrap().unwrap(), operators);
    // Paused, not even a fresh read promotes.
    assert!(
        !channels
            .promote_candidate(&operators, &rollback, later)
            .await
            .unwrap()
    );

    // Unpaused and read again, the pass promotes the rollback; a read from
    // before that promotion halts nothing.
    assert!(channels.unpause(&stable, later).await.unwrap());
    let fresh = channels.get(&stable).await.unwrap().unwrap();
    assert!(
        channels
            .promote_candidate(&fresh, &rollback, later)
            .await
            .unwrap()
    );
    assert!(!channels.halt(&fresh, &reason, later).await.unwrap());
    let promoted = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(promoted.target, Some(rollback));
    assert_eq!(promoted.candidate, None);

    // A pass halts only the channel it judged.
    assert!(
        channels
            .halt(&promoted, &reason, later + Duration::minutes(1))
            .await
            .unwrap()
    );

    // A channel that is gone is not found, as for every write.
    let missing = ChannelName::try_new("missing").unwrap();
    assert!(matches!(
        channels
            .halt(
                &ReleaseChannel {
                    name: missing.clone(),
                    ..promoted.clone()
                },
                &reason,
                later
            )
            .await,
        Err(ReleaseChannelError::NotFound(name)) if name == missing
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_edit_based_on_a_stale_read_is_refused_and_writes_nothing(pool: PgPool) {
    let channels = PgReleaseChannels::new(pool);
    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: ChannelSettings::default(),
            },
            now(),
        )
        .await
        .unwrap();
    // Two edits read the same settings; the first one's write lands.
    let read = channels.get(&stable).await.unwrap().unwrap().settings;
    let follows = ChannelSettings {
        follow_newest: true,
        ..read.clone()
    };
    channels
        .update_settings(&stable, &read, &follows, now())
        .await
        .unwrap();

    // The second would put follow_newest back to false: refused.
    assert!(matches!(
        channels
            .update_settings(
                &stable,
                &read,
                &ChannelSettings {
                    pause_on_rollback: false,
                    ..read.clone()
                },
                now(),
            )
            .await,
        Err(ReleaseChannelError::Changed(name)) if name == stable
    ));
    assert_eq!(
        channels.get(&stable).await.unwrap().unwrap().settings,
        follows
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_target_is_set_only_while_it_is_the_one_read(pool: PgPool) {
    let channels = PgReleaseChannels::new(pool);
    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(3).unwrap(),
                settings: ChannelSettings::default(),
            },
            now(),
        )
        .await
        .unwrap();
    let first = Version::parse("3.0.147").unwrap();
    let second = Version::parse("3.0.148").unwrap();

    let set = channels
        .set_target(&stable, None, &first, now())
        .await
        .unwrap();
    assert_eq!(set.target, Some(first.clone()));

    // A writer that read the channel before `first` landed is refused.
    assert!(matches!(
        channels.set_target(&stable, None, &second, now()).await,
        Err(ReleaseChannelError::Changed(_))
    ));
    let set = channels
        .set_target(&stable, Some(&first), &second, now())
        .await
        .unwrap();
    assert_eq!(set.target, Some(second));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_target_of_another_major_moves_the_channels_major(pool: PgPool) {
    let channels = PgReleaseChannels::new(pool);
    let stable = ChannelName::try_new("stable").unwrap();
    channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(3).unwrap(),
                settings: ChannelSettings::default(),
            },
            now(),
        )
        .await
        .unwrap();
    let three = Version::parse("3.0.148").unwrap();
    let four = Version::parse("4.0.2").unwrap();
    channels
        .set_target(&stable, None, &three, now())
        .await
        .unwrap();

    let moved = channels
        .set_target(&stable, Some(&three), &four, now())
        .await
        .unwrap();

    assert_eq!(moved.major, RuntimeMajor::try_new(4).unwrap());
    assert_eq!(moved.target, Some(four));
}
