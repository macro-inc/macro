use semver::Version;

use super::*;

#[test]
fn batch_sizes_take_the_ceiling_of_each_cumulative_percent() {
    let plan: BatchPlan = "1,10,50,100".parse().unwrap();

    assert_eq!(plan.batch_sizes(1000), vec![10, 90, 400, 500]);
    assert_eq!(plan.batch_sizes(250), vec![3, 22, 100, 125]);
}

#[test]
fn every_batch_updates_at_least_one_computer_until_none_are_left() {
    let plan: BatchPlan = "1,10,50,100".parse().unwrap();

    assert_eq!(plan.batch_sizes(3), vec![1, 1, 1]);
    assert_eq!(plan.batch_sizes(5), vec![1, 1, 1, 2]);
    assert_eq!(plan.batch_sizes(1), vec![1]);
    assert_eq!(plan.batch_sizes(0), Vec::<usize>::new());
}

#[test]
fn all_at_once_is_one_batch_of_every_computer() {
    assert_eq!(BatchPlan::all_at_once().batch_sizes(7), vec![7]);
    assert_eq!(BatchPlan::all_at_once().to_string(), "100");
}

#[test]
fn a_batch_plan_is_strictly_increasing_percents_ending_at_100() {
    assert_eq!(
        "1, 10,100".parse::<BatchPlan>().unwrap().percents(),
        &[1, 10, 100]
    );
    assert_eq!(
        "".parse::<BatchPlan>(),
        Err(InvalidReleaseChannel::Batches(BatchPlanError::NotAPercent(
            String::new()
        )))
    );
    assert_eq!(
        BatchPlan::try_new(vec![]),
        Err(InvalidReleaseChannel::Batches(BatchPlanError::Empty))
    );
    assert_eq!(
        "0,100".parse::<BatchPlan>(),
        Err(InvalidReleaseChannel::Batches(BatchPlanError::OutOfRange(
            0
        )))
    );
    assert_eq!(
        "10,101".parse::<BatchPlan>(),
        Err(InvalidReleaseChannel::Batches(BatchPlanError::OutOfRange(
            101
        )))
    );
    assert_eq!(
        "10,10,100".parse::<BatchPlan>(),
        Err(InvalidReleaseChannel::Batches(
            BatchPlanError::NotIncreasing
        ))
    );
    assert_eq!(
        "50,10,100".parse::<BatchPlan>(),
        Err(InvalidReleaseChannel::Batches(
            BatchPlanError::NotIncreasing
        ))
    );
    assert_eq!(
        "10,50".parse::<BatchPlan>(),
        Err(InvalidReleaseChannel::Batches(BatchPlanError::NotAll(50)))
    );
    assert_eq!(
        "10,half,100".parse::<BatchPlan>(),
        Err(InvalidReleaseChannel::Batches(BatchPlanError::NotAPercent(
            "half".to_owned()
        )))
    );
}

#[test]
fn channel_names_are_lowercase_slugs() {
    assert_eq!(ChannelName::try_new("stable").unwrap().as_str(), "stable");
    assert_eq!(
        ChannelName::try_new("1-canary").unwrap().as_str(),
        "1-canary"
    );
    assert!(ChannelName::try_new("").is_err());
    assert!(ChannelName::try_new("-stable").is_err());
    assert!(ChannelName::try_new("Stable").is_err());
    assert!(ChannelName::try_new("stable_1").is_err());
    assert!(ChannelName::try_new("a".repeat(63)).is_ok());
    assert!(ChannelName::try_new("a".repeat(64)).is_err());
}

#[test]
fn a_major_fits_a_smallint_and_includes_only_its_own_releases() {
    let major: RuntimeMajor = "2".parse().unwrap();

    assert!(major.includes(&Version::parse("2.4.1").unwrap()));
    assert!(major.includes(&Version::parse("2.5.0-rc.1").unwrap()));
    assert!(!major.includes(&Version::parse("3.0.0").unwrap()));
    assert_eq!(RuntimeMajor::try_new(32767).unwrap().get(), 32767);
    assert_eq!(
        RuntimeMajor::try_new(32768),
        Err(InvalidReleaseChannel::Major(32768))
    );
    assert_eq!(
        "-1".parse::<RuntimeMajor>(),
        Err(InvalidReleaseChannel::MajorText("-1".to_owned()))
    );
}

#[test]
fn a_downtime_limit_is_positive_and_fits_an_integer() {
    assert_eq!("90000".parse::<MaxUnavailableMs>().unwrap().get(), 90_000);
    assert_eq!(
        MaxUnavailableMs::try_new(0),
        Err(InvalidReleaseChannel::MaxUnavailable(0))
    );
    assert_eq!(
        MaxUnavailableMs::try_new(2_147_483_648),
        Err(InvalidReleaseChannel::MaxUnavailable(2_147_483_648))
    );
}

#[test]
fn a_pause_reason_is_not_blank_and_at_most_500_characters() {
    assert_eq!(
        PauseReason::try_new("rolled back on two computers")
            .unwrap()
            .as_str(),
        "rolled back on two computers"
    );
    assert_eq!(
        PauseReason::try_new("  "),
        Err(InvalidReleaseChannel::PauseReason)
    );
    assert!(PauseReason::try_new("é".repeat(500)).is_ok());
    assert_eq!(
        PauseReason::try_new("é".repeat(501)),
        Err(InvalidReleaseChannel::PauseReason)
    );
}

mod promotable {
    use std::sync::atomic::Ordering;

    use chrono::{TimeZone, Utc};

    use super::*;
    use crate::domain::fakes::FakeReleaseCatalog;
    use crate::domain::runtime_release::{RuntimeCatalogError, release_key};

    fn channel(major: u16) -> ReleaseChannel {
        let at = Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).unwrap();
        ReleaseChannel {
            name: ChannelName::try_new("stable").unwrap(),
            major: RuntimeMajor::try_new(u64::from(major)).unwrap(),
            target: None,
            candidate: None,
            settings: ChannelSettings::default(),
            pause: None,
            resumed_at: None,
            set_at: at,
            updated_at: at,
        }
    }

    /// The catalog with one record of `version` that names `major`.
    fn catalog_with(version: &str, major: u64) -> FakeReleaseCatalog {
        let catalog = FakeReleaseCatalog::default();
        catalog.put(
            &release_key(&Version::parse(version).unwrap()),
            serde_json::json!({
                "version": version,
                "sourceSha": "4f5c7d69c7fc685164701f4ec0a0b9b1768430a6",
                "digest": "0b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6f7a8b9c0d1e2f3a4b5c6d7e8f9a0b1c",
                "muppetApi": 5,
                "major": major,
                "drvPath": "/nix/store/aaaaaaaa-macro-agent-runtime-0.0.0.drv",
                "packages": {"teammate": version, "muppet": "0.0.0", "sdk": "1.2.3", "observability": "0.1.0"},
            })
            .to_string(),
        );
        catalog
    }

    #[tokio::test]
    async fn a_released_version_of_the_channels_major_is_promotable() {
        let catalog = catalog_with("1.4.0", 1);

        check_promotable(&catalog, &channel(1), &Version::parse("1.4.0").unwrap())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn an_unreleased_version_is_refused() {
        let catalog = catalog_with("1.4.0", 1);

        assert!(matches!(
            check_promotable(&catalog, &channel(1), &Version::parse("1.999.0").unwrap()).await,
            Err(PromoteRefusal::NotReleased(version)) if version == Version::parse("1.999.0").unwrap()
        ));
    }

    #[tokio::test]
    async fn a_release_of_another_major_is_refused() {
        let catalog = catalog_with("2.0.0", 2);

        assert!(matches!(
            check_promotable(&catalog, &channel(1), &Version::parse("2.0.0").unwrap()).await,
            Err(PromoteRefusal::WrongMajor {
                release_major: 2,
                ..
            })
        ));
    }

    #[tokio::test]
    async fn an_unreadable_catalog_refuses() {
        let catalog = catalog_with("1.4.0", 1);
        catalog.unavailable.store(true, Ordering::SeqCst);

        assert!(matches!(
            check_promotable(&catalog, &channel(1), &Version::parse("1.4.0").unwrap()).await,
            Err(PromoteRefusal::Catalog(RuntimeCatalogError::Unavailable(_)))
        ));
    }
}
