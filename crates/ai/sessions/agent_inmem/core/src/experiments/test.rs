use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use feature_flags_core::fake::FakeFeatureFlags;
use feature_flags_core::{FeatureFlags, FlagSnapshot, FlagValue};
use macro_user_id::user_id::MacroUserIdStr;

use super::*;

fn user(name: &str) -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from(format!("macro|{name}@example.com")).expect("valid user id")
}

struct CountingFlags<F> {
    inner: F,
    loads: Arc<AtomicUsize>,
}

impl<F: FeatureFlags> FeatureFlags for CountingFlags<F> {
    async fn load(&self, user_id: &MacroUserIdStr<'_>) -> Result<FlagSnapshot, rootcause::Report> {
        self.loads.fetch_add(1, Ordering::SeqCst);
        self.inner.load(user_id).await
    }
}

#[test]
fn defaults_are_strictly_fail_closed() {
    assert_eq!(
        AgentExperiments::default(),
        AgentExperiments {
            subagent_orchestrator: false,
            auto_skills: false,
            entity_routing: false,
            subagent_sibling_wakes: false,
            first_delegate_sdk_guidance: false,
        }
    );
    assert_eq!(
        ExperimentDefaults::prod().apply(ExperimentOverrides::default()),
        AgentExperiments::default()
    );
    assert_eq!(
        ExperimentDefaults::local().apply(ExperimentOverrides::default()),
        AgentExperiments::default()
    );
}

#[test]
fn child_subagent_structurally_disables_orchestrator_only() {
    let parent = AgentExperiments {
        subagent_orchestrator: true,
        auto_skills: true,
        entity_routing: true,
        subagent_sibling_wakes: false,
        first_delegate_sdk_guidance: true,
    };
    assert_eq!(
        parent.for_child_subagent(),
        AgentExperiments {
            subagent_orchestrator: false,
            auto_skills: true,
            entity_routing: true,
            subagent_sibling_wakes: false,
            first_delegate_sdk_guidance: true,
        }
    );
}

#[tokio::test]
async fn flagged_resolver_loads_one_snapshot_and_fails_closed() {
    let enabled = user("enabled");
    let disabled = user("disabled");
    let absent = user("absent");
    let failed = user("failed");

    let mut fake = FakeFeatureFlags::default();
    fake.set(
        enabled.clone(),
        Ok(FlagSnapshot::new([
            (
                SUBAGENT_ORCHESTRATOR_FLAG.to_owned(),
                FlagValue::Boolean(true),
            ),
            (AUTO_SKILLS_FLAG.to_owned(), FlagValue::Boolean(true)),
        ])),
    );
    fake.set(
        disabled.clone(),
        Ok(FlagSnapshot::new([
            (
                SUBAGENT_ORCHESTRATOR_FLAG.to_owned(),
                FlagValue::Boolean(false),
            ),
            (AUTO_SKILLS_FLAG.to_owned(), FlagValue::Boolean(false)),
        ])),
    );
    fake.set(absent.clone(), Ok(FlagSnapshot::default()));
    fake.set(failed.clone(), Err("provider unavailable".into()));

    let loads = Arc::new(AtomicUsize::new(0));
    let resolver = FlaggedExperimentResolver::new(
        CountingFlags {
            inner: fake,
            loads: Arc::clone(&loads),
        },
        ExperimentDefaults::prod(),
    );

    assert_eq!(
        resolver.resolve(&enabled).await,
        AgentExperiments {
            subagent_orchestrator: true,
            auto_skills: true,
            entity_routing: true,
            subagent_sibling_wakes: false,
            first_delegate_sdk_guidance: false,
        }
    );
    assert_eq!(loads.load(Ordering::SeqCst), 1);

    assert_eq!(
        resolver.resolve(&disabled).await,
        AgentExperiments::default()
    );
    assert_eq!(resolver.resolve(&absent).await, AgentExperiments::default());
    assert_eq!(resolver.resolve(&failed).await, AgentExperiments::default());
    assert_eq!(loads.load(Ordering::SeqCst), 4);
}

#[tokio::test]
async fn overrides_precede_snapshot_and_defaults() {
    let owner = user("override");
    let mut fake = FakeFeatureFlags::default();
    fake.set(
        owner.clone(),
        Ok(FlagSnapshot::new([
            (
                SUBAGENT_ORCHESTRATOR_FLAG.to_owned(),
                FlagValue::Boolean(true),
            ),
            (AUTO_SKILLS_FLAG.to_owned(), FlagValue::Boolean(false)),
        ])),
    );
    let resolver = FlaggedExperimentResolver::new(fake, ExperimentDefaults::prod()).with_overrides(
        ExperimentOverrides {
            subagent_orchestrator: Some(false),
            auto_skills: Some(true),
            entity_routing: None,
            subagent_sibling_wakes: Some(true),
            first_delegate_sdk_guidance: Some(true),
        },
    );

    assert_eq!(
        resolver.resolve(&owner).await,
        AgentExperiments {
            subagent_orchestrator: false,
            auto_skills: true,
            entity_routing: false,
            subagent_sibling_wakes: true,
            first_delegate_sdk_guidance: true,
        }
    );
}

#[tokio::test]
async fn static_experiments_returns_configured_flags() {
    let owner = user("static");
    assert_eq!(
        StaticExperiments::default().resolve(&owner).await,
        AgentExperiments::default()
    );
    let enabled = AgentExperiments {
        subagent_orchestrator: true,
        ..Default::default()
    };
    assert_eq!(StaticExperiments(enabled).resolve(&owner).await, enabled);
}

#[test]
fn sibling_batching_can_only_come_from_the_deployment_override() {
    let snapshot = FlagSnapshot::new([("subagent-sibling-wakes".into(), FlagValue::Boolean(true))]);
    assert!(
        !AgentExperiments::from_snapshot(
            &snapshot,
            ExperimentDefaults::prod(),
            ExperimentOverrides::default(),
        )
        .subagent_sibling_wakes
    );
    let overrides = ExperimentOverrides {
        subagent_sibling_wakes: Some(true),
        ..Default::default()
    };
    assert!(
        ExperimentDefaults::local()
            .apply(overrides)
            .subagent_sibling_wakes
    );
}
