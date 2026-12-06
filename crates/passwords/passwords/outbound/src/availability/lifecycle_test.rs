use crate::test_support::{fakes::*, lifecycle_fixture::Fixture};
use macro_user_id::user_id::MacroUserIdStr;
use passwords_core::service::PasswordService;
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
async fn empty_maintenance_needs_no_flags_or_provider_calls() {
    use crate::availability::PasswordAvailability;
    let provider = Arc::new(FakeProvider::new());
    let service = PasswordService {
        setup: Arc::new(crate::test_support::fakes::NoSetup),
        changes: Arc::new(passwords_core::ports::NoVaultChanges),
        repository: Arc::new(FakeRepository::new()),
        provider: provider.clone(),
        availability: Arc::new(PasswordAvailability {
            flags: NoFlagEvaluation,
        }),
    };
    assert_eq!(service.cleanup_retired_items().await.unwrap(), 0);
    assert_eq!(service.cleanup_expired_totp_enrollments().await.unwrap(), 0);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
}
