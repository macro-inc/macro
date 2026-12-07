use gh_workflow::expr::typed::input;

use super::{JobPriority, Runner};

#[test]
fn production_starts_before_dev() {
    assert!(JobPriority::Production.value() < JobPriority::Dev.value());
}

#[test]
fn priority_follows_the_cache_tag() {
    assert_eq!(
        Runner::Mid
            .with_cache_tag("web-ci")
            .with_priority(JobPriority::Production)
            .to_string(),
        "namespace-profile-linux-mid;overrides.cache-tag=web-ci;job.priority=10",
    );
    assert_eq!(
        Runner::Small.with_priority(JobPriority::Dev).to_string(),
        "namespace-profile-linux-small;job.priority=50",
    );
}

#[test]
fn a_label_without_settings_is_the_runner() {
    assert_eq!(
        Runner::Mid.with_cache_tag("web-ci").to_string(),
        "namespace-profile-linux-mid;overrides.cache-tag=web-ci",
    );
}

#[test]
fn environment_priority_resolves_in_the_label() {
    assert_eq!(
        Runner::Mid
            .with_environment_priority(input("environment"))
            .to_string(),
        "namespace-profile-linux-mid;job.priority=${{ inputs.environment == 'prod' && '10' || '50' }}",
    );
}
