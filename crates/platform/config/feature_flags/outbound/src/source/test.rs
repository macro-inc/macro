use super::*;

const TIMEOUT: Duration = Duration::from_secs(2);

fn settings_in(
    source: FlagsSource,
    refresh_secs: Option<NonZeroU64>,
    environment: Environment,
) -> Result<FlagSettings, Report> {
    FlagSettings::with_origins(
        source,
        refresh_secs,
        "https://us.i.posthog.com".to_owned(),
        "http://flagpig:8486".to_owned(),
        environment,
    )
}

fn settings(source: FlagsSource) -> FlagSettings {
    settings_in(source, None, Environment::Local).unwrap()
}

#[test]
fn the_source_reads_posthog_or_flagpig_and_nothing_else() {
    assert_eq!(
        "posthog".parse::<FlagsSource>().unwrap(),
        FlagsSource::PostHog
    );
    assert_eq!(
        "flagpig".parse::<FlagsSource>().unwrap(),
        FlagsSource::FlagPig
    );
    assert!("launchdarkly".parse::<FlagsSource>().is_err());
    assert_eq!(FlagsSource::default(), FlagsSource::PostHog);
}

#[test]
fn flagpig_is_refused_outside_local_stacks() {
    for environment in [Environment::Production, Environment::Develop] {
        assert!(
            settings_in(FlagsSource::FlagPig, None, environment).is_err(),
            "{environment:?}"
        );
        assert!(settings_in(FlagsSource::PostHog, None, environment).is_ok());
    }
    assert!(settings_in(FlagsSource::FlagPig, None, Environment::Local).is_ok());
}

#[test]
fn unset_refresh_keeps_each_readers_interval_and_a_number_replaces_it() {
    let unset = settings(FlagsSource::PostHog).refresh();
    assert_eq!(unset.or(Duration::from_secs(60)), Duration::from_secs(60));

    let two = settings_in(FlagsSource::FlagPig, NonZeroU64::new(2), Environment::Local)
        .unwrap()
        .refresh();
    assert_eq!(two.or(Duration::from_secs(60)), Duration::from_secs(2));
}

#[test]
fn the_source_picks_the_reader() {
    let posthog = FeatureFlagsClient::optional(
        &settings(FlagsSource::PostHog),
        Some("project-key"),
        TIMEOUT,
    )
    .unwrap();
    assert!(matches!(posthog, Some(client) if matches!(client.reader(), Reader::PostHog(_))));

    let flagpig = FeatureFlagsClient::optional(
        &settings(FlagsSource::FlagPig),
        Some("project-key"),
        TIMEOUT,
    )
    .unwrap();
    assert!(matches!(flagpig, Some(client) if matches!(client.reader(), Reader::FlagPig(_))));
}

#[test]
fn without_a_posthog_key_only_flagpig_reads_flags() {
    let posthog =
        FeatureFlagsClient::optional(&settings(FlagsSource::PostHog), None, TIMEOUT).unwrap();
    assert!(posthog.is_none(), "PostHog without a key: flags off");
    let blank =
        FeatureFlagsClient::optional(&settings(FlagsSource::PostHog), Some(" "), TIMEOUT).unwrap();
    assert!(blank.is_none(), "a blank key counts as none");
    assert!(FeatureFlagsClient::new(&settings(FlagsSource::PostHog), " ", TIMEOUT).is_err());

    let flagpig =
        FeatureFlagsClient::optional(&settings(FlagsSource::FlagPig), None, TIMEOUT).unwrap();
    assert!(matches!(flagpig, Some(client) if matches!(client.reader(), Reader::FlagPig(_))));
}

#[test]
fn hosted_dev_reads_the_dev_value_over_posthogs_answer() {
    let posthog_off = FlagSnapshot::new([(
        feature_flags_core::flags::ENABLE_TASK_TREE.key().to_owned(),
        feature_flags_core::FlagValue::Boolean(false),
    )]);

    let read = apply(hosted_dev(Environment::Develop), posthog_off);

    assert!(read.is_enabled(feature_flags_core::flags::ENABLE_TASK_TREE));
}

#[test]
fn hosted_dev_reads_posthog_for_a_flag_without_a_dev_value() {
    let posthog_on = FlagSnapshot::new([(
        feature_flags_core::flags::ENABLE_GANTT.key().to_owned(),
        feature_flags_core::FlagValue::Boolean(true),
    )]);

    let read = apply(hosted_dev(Environment::Develop), posthog_on);

    assert!(read.is_enabled(feature_flags_core::flags::ENABLE_GANTT));
    assert!(
        !apply(hosted_dev(Environment::Develop), FlagSnapshot::default())
            .is_enabled(feature_flags_core::flags::ENABLE_GANTT)
    );
}

#[test]
fn local_and_production_never_read_dev_values() {
    for environment in [Environment::Local, Environment::Production] {
        let read = apply(hosted_dev(environment), FlagSnapshot::default());

        assert!(
            !read.is_enabled(feature_flags_core::flags::ENABLE_TASK_TREE),
            "{environment:?}"
        );
    }
}
