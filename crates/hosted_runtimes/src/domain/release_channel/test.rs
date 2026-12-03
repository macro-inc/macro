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
