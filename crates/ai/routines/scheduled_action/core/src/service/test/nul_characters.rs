//! A routine holding a NUL character is refused by saving and reported by
//! checking, before anything reaches the store.

use super::*;
use crate::code_check::test::Checker;
use crate::code_upgrade::NoCodeUpgrades;

/// A code step whose code holds U+0000 itself, where its author meant the
/// escape.
const NUL_SOURCE: &str = "export async function main() { return 'a\u{0}b'; }";

fn checking(repo: &Arc<FakeRepo>) -> impl ScheduledActionService {
    let (tx, mut rx) = tokio::sync::mpsc::channel(32);
    tokio::spawn(async move { while rx.recv().await.is_some() {} });
    ScheduledActionServiceImpl::new(
        Arc::clone(repo),
        Arc::new(FakeExecutor::default()),
        tx,
        grants(repo),
    )
    .with_event_routines(Rollout(Some(true)))
    .with_code(Arc::new(Checker::default()), Arc::new(NoCodeUpgrades))
}

fn code_routine(source: &str) -> ActionConfiguration {
    program_configuration(
        json!({ "type": "cron", "schedule": "0 0 9 * * *", "timezone": "UTC" }),
        json!([{ "type": "code", "title": "Post the digest", "source": source }]),
    )
}

fn nul_refusal() -> ActionPolicyError {
    ActionPolicyError::NulCharacter("the code of step 1".into())
}

#[tokio::test]
async fn saving_refuses_a_nul_and_stores_nothing() {
    let repo = Arc::new(FakeRepo::default());
    let svc = checking(&repo);

    assert_policy(
        svc.create_action(&user_principal(), code_routine(NUL_SOURCE))
            .await,
        nul_refusal(),
    );
    assert!(repo.actions.lock().unwrap().is_empty());

    // The escape, written as text, is what the code meant, and saves.
    svc.create_action(
        &user_principal(),
        code_routine("export async function main() { return 'a\\u0000b'; }"),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn checking_reports_the_nul_saving_would_refuse() {
    let repo = Arc::new(FakeRepo::default());
    let svc = checking(&repo);

    let check = svc
        .check_action(
            &user_principal(),
            code_routine(NUL_SOURCE),
            Vec::new(),
            Vec::new(),
            None,
        )
        .await
        .unwrap();

    assert!(!check.ok);
    assert_eq!(check.problems, [nul_refusal().for_caller()]);
}

#[tokio::test]
async fn updating_refuses_a_nul_and_keeps_the_stored_routine() {
    let repo = Arc::new(FakeRepo::default());
    let svc = checking(&repo);
    let created = svc
        .create_action(
            &user_principal(),
            code_routine("export async function main() {}"),
        )
        .await
        .unwrap();
    let id = created.id.unwrap();

    for input in [
        code_routine(NUL_SOURCE),
        ActionConfiguration {
            automated_runs: None,
            armed_by: None,
            name: "Weekly\u{0} digest".into(),
            ..code_routine("export async function main() {}")
        },
    ] {
        let refused = svc
            .update_action(edit_receipt(id), update(input), Requester::Person)
            .await
            .unwrap_err();
        assert!(
            matches!(
                refused.downcast_ref::<ActionPolicyError>(),
                Some(ActionPolicyError::NulCharacter(_))
            ),
            "{refused:?}"
        );
    }
    let stored = repo.actions.lock().unwrap().clone();
    assert_eq!(stored.len(), 1);
    assert_eq!(
        stored[0].configuration_revision,
        created.configuration_revision
    );
    assert_eq!(stored[0].task, created.task);
}
