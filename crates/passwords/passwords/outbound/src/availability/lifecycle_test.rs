use crate::test_support::{fakes::*, lifecycle_fixture::Fixture};
use macro_user_id::user_id::MacroUserIdStr;
use passwords_core::{models::*, service::PasswordService};
use std::sync::{Arc, atomic::Ordering};

// A maintenance call must never need either an actor or a service flag identity.
struct NoFlagEvaluation;
impl feature_flags_core::FeatureFlags for NoFlagEvaluation {
    async fn load(
        &self,
        _: &MacroUserIdStr<'_>,
    ) -> Result<feature_flags_core::FlagSnapshot, rootcause::Report> {
        panic!("maintenance must not evaluate rollout flags")
    }
}

#[tokio::test]
async fn maintenance_recovers_retained_work_without_flag_evaluation() {
    use crate::availability::PasswordAvailability;
    let mut f = Fixture::new().await;
    f.provider.fail_delete.store(true, Ordering::SeqCst);
    assert!(f.service.delete(&f.actor, f.team, f.item).await.is_err());
    f.service.availability = Arc::new(PasswordAvailability {
        flags: NoFlagEvaluation,
        provider_configured: true,
    });
    f.provider.fail_delete.store(false, Ordering::SeqCst);
    assert_eq!(f.service.cleanup_retired_items().await.unwrap(), 1);
    assert_eq!(
        f.service.cleanup_expired_totp_enrollments().await.unwrap(),
        0
    );
    f.service.purge_team(f.team).await.unwrap();
    assert_eq!(*f.provider.purged.lock().unwrap(), vec![f.team]);
}

#[tokio::test]
async fn empty_maintenance_needs_neither_flags_nor_provider_configuration() {
    use crate::availability::PasswordAvailability;
    let provider = Arc::new(FakeProvider::new());
    let service = PasswordService {
        setup: Arc::new(crate::test_support::fakes::NoSetup),
        changes: Arc::new(passwords_core::ports::NoVaultChanges),
        repository: Arc::new(FakeRepository::new()),
        provider: provider.clone(),
        availability: Arc::new(PasswordAvailability {
            flags: NoFlagEvaluation,
            provider_configured: false,
        }),
    };
    assert_eq!(service.cleanup_retired_items().await.unwrap(), 0);
    assert_eq!(service.cleanup_expired_totp_enrollments().await.unwrap(), 0);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn retained_work_without_provider_configuration_remains_retryable() {
    use crate::availability::PasswordAvailability;
    let mut f = Fixture::new().await;
    f.provider.fail_delete.store(true, Ordering::SeqCst);
    assert!(f.service.delete(&f.actor, f.team, f.item).await.is_err());
    f.service.availability = Arc::new(PasswordAvailability {
        flags: NoFlagEvaluation,
        provider_configured: false,
    });
    let provider_calls = f.provider.calls.load(Ordering::SeqCst);
    assert_eq!(f.service.cleanup_retired_items().await.unwrap(), 0);
    assert!(matches!(
        f.service.purge_team(f.team).await,
        Err(Error::Unavailable)
    ));
    assert_eq!(f.provider.calls.load(Ordering::SeqCst), provider_calls);
    assert!(f.repository.records.lock().unwrap()[&f.item.0].deleting);
    assert!(f.provider.stored.lock().unwrap().contains_key(&f.item.0));
    assert!(f.repository.closed_teams.lock().unwrap().is_empty());
}

#[test]
fn maintenance_readiness_never_evaluates_rollout_flags() {
    use passwords_core::ports::Availability;
    for provider_configured in [false, true] {
        let availability = super::PasswordAvailability {
            flags: NoFlagEvaluation,
            provider_configured,
        };
        assert_eq!(availability.require_provider().is_ok(), provider_configured);
    }
}
