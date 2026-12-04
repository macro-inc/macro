use super::*;

#[tokio::test]
async fn scripted_process_answers_its_stdin_and_exits_with_the_scripted_code() {
    let mut process = scripted_process::<FakeError>(|stdin| {
        assert_eq!(stdin, b"{\"command\":\"status\",\"agent\":\"claude\"}\n");
        (
            b"{\"result\":\"signed_out\",\"agent\":\"claude\"}\n".to_vec(),
            0,
        )
    });

    process
        .stdin
        .write_all(b"{\"command\":\"status\",\"agent\":\"claude\"}\n")
        .await
        .unwrap();
    process.stdin.shutdown().await.unwrap();
    let mut stdout = String::new();
    process.stdout.read_to_string(&mut stdout).await.unwrap();

    assert_eq!(stdout, "{\"result\":\"signed_out\",\"agent\":\"claude\"}\n");
    assert_eq!(process.exit.await.unwrap(), 0);
}

#[tokio::test]
async fn fake_release_channels_keep_the_first_pause_and_promote_only_the_named_candidate() {
    use crate::domain::ports::ReleaseChannels;
    use crate::domain::release_channel::{
        ChannelName, ChannelSettings, NewReleaseChannel, PauseReason, ReleaseChannelError,
        RuntimeMajor,
    };
    use semver::Version;

    let channels = FakeReleaseChannels::default();
    let stable = ChannelName::try_new("stable").unwrap();
    let computer = ComputerId::new_from_uuid(Uuid::from_u128(7));
    channels.add_computer(computer);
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
            .set_candidate(&stable, &Version::parse("2.0.0").unwrap(), now())
            .await,
        Err(ReleaseChannelError::WrongMajor { .. })
    ));
    let read = channels
        .set_candidate(&stable, &Version::parse("1.2.0").unwrap(), now())
        .await
        .unwrap();
    assert!(
        !channels
            .promote_candidate(&read, &Version::parse("1.1.0").unwrap(), now())
            .await
            .unwrap()
    );
    assert!(
        channels
            .promote_candidate(&read, &Version::parse("1.2.0").unwrap(), now())
            .await
            .unwrap()
    );

    let first = PauseReason::try_new("first").unwrap();
    assert!(channels.pause(&stable, &first, now()).await.unwrap());
    assert!(
        !channels
            .pause(&stable, &PauseReason::try_new("second").unwrap(), now())
            .await
            .unwrap()
    );
    assert!(
        !channels
            .mark_pause_notified(&stable, now() - chrono::Duration::seconds(1), now())
            .await
            .unwrap(),
        "a page about another pause"
    );
    assert!(
        channels
            .mark_pause_notified(&stable, now(), now())
            .await
            .unwrap()
    );
    assert!(
        !channels
            .mark_pause_notified(&stable, now(), now())
            .await
            .unwrap()
    );
    assert!(matches!(
        channels
            .update_settings(
                &ChannelName::try_new("missing").unwrap(),
                &ChannelSettings::default(),
                &ChannelSettings {
                    is_default: true,
                    ..ChannelSettings::default()
                },
                now(),
            )
            .await,
        Err(ReleaseChannelError::NotFound(_))
    ));
    assert!(matches!(
        channels
            .set_candidate(&stable, &Version::parse("1.3.0+build.1").unwrap(), now())
            .await,
        Err(ReleaseChannelError::BuildMetadata(_))
    ));
    let stored = channels.get(&stable).await.unwrap().unwrap();
    assert_eq!(stored.target, Some(Version::parse("1.2.0").unwrap()));
    assert_eq!(stored.candidate, None);
    assert_eq!(stored.pause.unwrap().reason, first);

    assert_eq!(
        channels
            .set_computer_channel(computer, Some(&stable))
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        channels.set_computer_channel(computer, None).await.unwrap(),
        Some(stable)
    );
}

#[tokio::test]
async fn fake_release_channels_refuse_an_edit_based_on_a_stale_read() {
    use crate::domain::ports::ReleaseChannels;
    use crate::domain::release_channel::{
        ChannelName, ChannelSettings, NewReleaseChannel, ReleaseChannelError, RuntimeMajor,
    };

    let channels = FakeReleaseChannels::default();
    let stable = ChannelName::try_new("stable").unwrap();
    let read = ChannelSettings::default();
    channels
        .create(
            NewReleaseChannel {
                name: stable.clone(),
                major: RuntimeMajor::try_new(1).unwrap(),
                settings: read.clone(),
            },
            now(),
        )
        .await
        .unwrap();
    let follows = ChannelSettings {
        follow_newest: true,
        ..read.clone()
    };
    channels
        .update_settings(&stable, &read, &follows, now())
        .await
        .unwrap();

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
    // A second default is still refused after one check-and-write under one
    // lock.
    let canary = ChannelName::try_new("canary").unwrap();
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
        .await
        .unwrap();
    assert!(matches!(
        channels
            .update_settings(
                &stable,
                &follows,
                &ChannelSettings {
                    is_default: true,
                    ..follows.clone()
                },
                now(),
            )
            .await,
        Err(ReleaseChannelError::DefaultTaken)
    ));
    assert!(matches!(
        channels
            .create(
                NewReleaseChannel {
                    name: canary.clone(),
                    major: RuntimeMajor::try_new(1).unwrap(),
                    settings: ChannelSettings::default(),
                },
                now(),
            )
            .await,
        Err(ReleaseChannelError::Exists(name)) if name == canary
    ));
}
