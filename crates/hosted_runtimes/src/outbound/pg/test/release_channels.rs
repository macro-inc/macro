use semver::Version;

use super::*;
use crate::domain::ports::ReleaseChannels;
use crate::domain::release_channel::{
    BatchPlan, ChannelName, ChannelPause, ChannelSettings, MaxUnavailableMs, NewReleaseChannel,
    PauseReason, ReleaseChannel, ReleaseChannelError, RuntimeMajor,
};
use crate::outbound::pg::PgReleaseChannels;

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
            image_target: None,
            image_candidate: None,
            image_target_set: None,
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
            .promote_candidate(&stable, &Version::parse("1.3.0").unwrap(), promoted_at)
            .await
            .unwrap()
    );
    assert!(
        channels
            .promote_candidate(&stable, &Version::parse("1.4.0-rc.1").unwrap(), promoted_at)
            .await
            .unwrap()
    );
    let promoted = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(promoted.target, Some(Version::parse("1.4.0-rc.1").unwrap()));
    assert_eq!(promoted.candidate, None);
    assert_eq!(promoted.set_at, promoted_at);
    assert!(
        !channels
            .promote_candidate(&stable, &Version::parse("1.4.0-rc.1").unwrap(), promoted_at)
            .await
            .unwrap(),
        "a promoted candidate is promoted once"
    );

    let edited = channels
        .update_settings(
            &stable,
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
            .update_settings(&missing, &ChannelSettings::default(), now())
            .await,
        Err(ReleaseChannelError::NotFound(name)) if name == missing
    ));
    assert!(matches!(
        channels
            .promote_candidate(&missing, &Version::parse("1.0.0").unwrap(), now())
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

    assert!(matches!(
        channels
            .set_candidate(&stable, &Version::parse("1.2.0+build.5").unwrap(), now())
            .await,
        Err(ReleaseChannelError::BuildMetadata(version)) if version.to_string() == "1.2.0+build.5"
    ));
    assert!(matches!(
        channels
            .promote_candidate(&stable, &Version::parse("1.2.0+build.5").unwrap(), now())
            .await,
        Err(ReleaseChannelError::BuildMetadata(_))
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_computer_is_pinned_to_a_channel_and_records_its_runtime(pool: PgPool) {
    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone(), policy());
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
    channels
        .record_runtime_version(computer, &Version::parse("1.4.0").unwrap())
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
    assert!(matches!(
        channels
            .record_runtime_version(unknown, &Version::parse("1.4.0").unwrap())
            .await,
        Err(ReleaseChannelError::UnknownComputer(id)) if id == unknown
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_channel_takes_an_image_candidate_and_promotes_it(pool: PgPool) {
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
    let first = Version::new(3, 0, 4);

    // Images are released major.minor.patch only.
    for refused in ["3.0.5-rc.1", "3.0.5+build"] {
        assert!(matches!(
            channels
                .set_image_candidate(&stable, &Version::parse(refused).unwrap(), now())
                .await,
            Err(ReleaseChannelError::ImageVersion(_))
        ));
    }
    let channel = channels
        .set_image_candidate(&stable, &first, now())
        .await
        .unwrap();
    assert_eq!(channel.image_candidate, Some(first.clone()));
    assert_eq!(channel.image_target, None);
    // The runtime release is untouched.
    assert_eq!(channel.candidate, None);

    // Only the candidate as read is promoted.
    assert!(
        !channels
            .promote_image_candidate(&stable, &Version::new(3, 0, 5), now())
            .await
            .unwrap()
    );
    assert!(
        channels
            .promote_image_candidate(&stable, &first, now())
            .await
            .unwrap()
    );
    let channel = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(channel.image_target, Some(first.clone()));
    assert_eq!(channel.image_candidate, None);
    assert!(
        !channels
            .promote_image_candidate(&stable, &first, now())
            .await
            .unwrap()
    );
    let missing = ChannelName::try_new("missing").unwrap();
    assert!(matches!(
        channels.set_image_candidate(&missing, &first, now()).await,
        Err(ReleaseChannelError::NotFound(_))
    ));
    assert!(matches!(
        channels
            .promote_image_candidate(&missing, &first, now())
            .await,
        Err(ReleaseChannelError::NotFound(_))
    ));
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn a_new_computer_takes_its_channels_image_target_and_nothing_else(pool: PgPool) {
    use crate::domain::image::{ChannelImage, GuestImage};
    use crate::domain::ports::ComputerRepo;

    insert_team(&pool).await;
    let repo = PgComputerRepo::new(pool.clone(), policy());
    host(&repo, "channel-image-host", 32, 0, 2).await;
    let computer = bought(&repo, 1).await.id;
    let channels = PgReleaseChannels::new(pool.clone());
    let stable = ChannelName::try_new("stable").unwrap();
    let canary = ChannelName::try_new("canary").unwrap();

    // No channel at all.
    assert_eq!(
        repo.channel_image(computer).await.unwrap(),
        ChannelImage::NoChannel
    );

    for (name, is_default) in [(&stable, true), (&canary, false)] {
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
    }
    // The default channel, before it has an image.
    assert_eq!(
        repo.channel_image(computer).await.unwrap(),
        ChannelImage::NoTarget(stable.clone())
    );

    let release = Version::new(1, 2, 3);
    channels
        .set_image_candidate(&stable, &release, now())
        .await
        .unwrap();
    assert!(
        channels
            .promote_image_candidate(&stable, &release, now())
            .await
            .unwrap()
    );
    assert_eq!(
        repo.channel_image(computer).await.unwrap(),
        ChannelImage::Target(GuestImage::try_new("macro-box/1.2.3").unwrap())
    );

    // A computer pinned to a channel without an image never falls back to
    // the default's.
    channels
        .set_computer_channel(computer, Some(&canary))
        .await
        .unwrap();
    assert_eq!(
        repo.channel_image(computer).await.unwrap(),
        ChannelImage::NoTarget(canary.clone())
    );
    let pinned = Version::new(1, 3, 0);
    channels
        .set_image_candidate(&canary, &pinned, now())
        .await
        .unwrap();
    channels
        .promote_image_candidate(&canary, &pinned, now())
        .await
        .unwrap();
    assert_eq!(
        repo.channel_image(computer).await.unwrap(),
        ChannelImage::Target(GuestImage::try_new("macro-box/1.3.0").unwrap())
    );
}

#[sqlx::test(migrator = "MACRO_DB_MIGRATIONS")]
async fn an_image_target_is_set_directly_and_names_the_one_it_replaced(pool: PgPool) {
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
    let candidate = Version::new(3, 0, 9);
    channels
        .set_image_candidate(&stable, &candidate, now())
        .await
        .unwrap();

    assert_eq!(
        channels
            .set_image_target(&stable, &Version::new(3, 0, 4), "ops-a", now())
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        channels
            .set_image_target(&stable, &Version::new(3, 0, 5), "ops-b", now())
            .await
            .unwrap(),
        Some(Version::new(3, 0, 4))
    );
    let channel = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(channel.image_target, Some(Version::new(3, 0, 5)));
    // Who set it last, and when, is kept on the row.
    assert_eq!(
        channel.image_target_set,
        Some(crate::domain::release_channel::ImageTargetSet {
            by: "ops-b".to_owned(),
            at: now(),
        })
    );
    // The candidate stays.
    assert_eq!(channel.image_candidate, Some(candidate.clone()));
    // A promotion sets the target, so no one set it by hand any more.
    assert!(
        channels
            .promote_image_candidate(&stable, &candidate, now())
            .await
            .unwrap()
    );
    let channel = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(channel.image_target, Some(candidate));
    assert_eq!(channel.image_target_set, None);

    assert!(matches!(
        channels
            .set_image_target(
                &stable,
                &Version::parse("3.0.6-rc.1").unwrap(),
                "ops-a",
                now()
            )
            .await,
        Err(ReleaseChannelError::ImageVersion(_))
    ));
    let missing = ChannelName::try_new("missing").unwrap();
    assert!(matches!(
        channels
            .set_image_target(&missing, &Version::new(3, 0, 5), "ops-a", now())
            .await,
        Err(ReleaseChannelError::NotFound(_))
    ));
}
