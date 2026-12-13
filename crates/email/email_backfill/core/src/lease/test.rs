use super::*;

const ALL: [BackfillJobStatus; 5] = [
    BackfillJobStatus::Init,
    BackfillJobStatus::InProgress,
    BackfillJobStatus::Complete,
    BackfillJobStatus::Cancelled,
    BackfillJobStatus::Failed,
];

fn state(status: BackfillJobStatus, initialized: bool) -> Option<JobInitState> {
    Some(JobInitState {
        status,
        initialized,
    })
}

#[test]
fn a_claimed_lease_returns_its_token() {
    let token = Uuid::now_v7();
    assert_eq!(
        InitLeaseClaim::from(InitLeaseAttempt::Claimed(token)),
        InitLeaseClaim::Claimed(token)
    );
}

#[test]
fn a_refused_claim_is_busy_only_while_initialization_is_pending() {
    assert_eq!(
        InitLeaseClaim::from(InitLeaseAttempt::Refused(state(
            BackfillJobStatus::Init,
            false
        ))),
        InitLeaseClaim::Busy
    );
    assert_eq!(
        InitLeaseClaim::from(InitLeaseAttempt::Refused(state(
            BackfillJobStatus::Init,
            true
        ))),
        InitLeaseClaim::Complete
    );
    for status in ALL.into_iter().filter(|s| *s != BackfillJobStatus::Init) {
        for initialized in [false, true] {
            assert_eq!(
                InitLeaseClaim::from(InitLeaseAttempt::Refused(state(status, initialized))),
                InitLeaseClaim::Complete,
                "{status} initialized={initialized}"
            );
        }
    }
    assert_eq!(
        InitLeaseClaim::from(InitLeaseAttempt::Refused(None)),
        InitLeaseClaim::NotFound
    );
}

#[test]
fn a_refused_renewal_is_lost_only_while_initialization_is_pending() {
    assert_eq!(
        InitLeaseRenewal::from(InitRenewalAttempt::Renewed),
        InitLeaseRenewal::Renewed
    );
    assert_eq!(
        InitLeaseRenewal::from(InitRenewalAttempt::Refused(state(
            BackfillJobStatus::Init,
            false
        ))),
        InitLeaseRenewal::Lost
    );
    assert_eq!(
        InitLeaseRenewal::from(InitRenewalAttempt::Refused(state(
            BackfillJobStatus::Init,
            true
        ))),
        InitLeaseRenewal::Complete
    );
    assert_eq!(
        InitLeaseRenewal::from(InitRenewalAttempt::Refused(state(
            BackfillJobStatus::InProgress,
            false
        ))),
        InitLeaseRenewal::Complete
    );
    assert_eq!(
        InitLeaseRenewal::from(InitRenewalAttempt::Refused(None)),
        InitLeaseRenewal::NotFound
    );
}

#[test]
fn a_refused_completion_reads_the_status() {
    assert_eq!(
        BackfillCompletion::from(CompletionAttempt::Completed),
        BackfillCompletion::Completed
    );
    for status in ALL {
        let expected = match status {
            BackfillJobStatus::Init | BackfillJobStatus::InProgress => {
                BackfillCompletion::LeaseLost
            }
            _ => BackfillCompletion::AlreadyTerminal,
        };
        assert_eq!(
            BackfillCompletion::from(CompletionAttempt::Refused(Some(status))),
            expected,
            "{status}"
        );
    }
    assert_eq!(
        BackfillCompletion::from(CompletionAttempt::Refused(None)),
        BackfillCompletion::NotFound
    );
}
