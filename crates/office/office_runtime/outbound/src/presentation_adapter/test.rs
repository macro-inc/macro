use super::*;

fn live_error(err: OfficeRuntimeError) -> Option<LivePresentationError> {
    edit_error(err).downcast::<LivePresentationError>().ok()
}

#[test]
fn rejected_operations_reach_the_caller_unchanged() {
    assert!(matches!(
        live_error(OfficeRuntimeError::InvalidRequest("no shape 99".to_owned())),
        Some(LivePresentationError::Rejected(message)) if message == "no shape 99"
    ));
}

#[test]
fn a_room_that_keeps_changing_is_busy() {
    assert!(matches!(
        live_error(OfficeRuntimeError::ConflictBusy),
        Some(LivePresentationError::Busy)
    ));
}

#[test]
fn upload_states_the_caller_can_wait_out_or_fix_are_rejections() {
    for err in [
        OfficeRuntimeError::LegacyArchivePending,
        OfficeRuntimeError::LegacyArchiveMissing,
        OfficeRuntimeError::LegacyArchiveFailed(None),
        OfficeRuntimeError::UnsupportedFileType,
    ] {
        assert!(matches!(
            live_error(err),
            Some(LivePresentationError::Rejected(_))
        ));
    }
}

#[test]
fn infrastructure_failures_stay_ours() {
    assert!(live_error(OfficeRuntimeError::Backend("sync down".to_owned())).is_none());
}
