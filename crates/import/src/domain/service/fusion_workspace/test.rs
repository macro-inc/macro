use super::*;
use crate::domain::models::RunErrorKind;
use crate::domain::service::failure_kind;

#[test]
fn a_file_fusion_cannot_hand_over_says_why_on_its_row() {
    assert_eq!(
        write_failure_text(&FusionError::TooLarge.into()),
        plan::Skipped::TooLarge.reason()
    );
    assert_eq!(
        write_failure_text(&FusionError::NoStorage.into()),
        plan::Skipped::NoStorage.reason()
    );
    assert_eq!(
        write_failure_text(&ImportError::NotReady("The folder it sits in is gone.")),
        "The folder it sits in is gone."
    );
}

#[test]
fn any_other_failure_reads_from_its_kind_never_autodesks_text() {
    let text = write_failure_text(&FusionError::Unavailable { status: 503 }.into());
    assert_eq!(text, "Autodesk Fusion couldn't be reached.");
    let text = write_failure_text(&FusionError::NeedsReauth.into());
    assert!(text.contains("reconnect Autodesk Fusion"), "{text}");
}

#[test]
fn a_run_failure_keeps_the_kind_of_what_autodesk_answered() {
    for (error, kind) in [
        (FusionError::NotConnected, RunErrorKind::NotConnected),
        (FusionError::NeedsReauth, RunErrorKind::AccessLost),
        (FusionError::Forbidden, RunErrorKind::Forbidden),
        (FusionError::NotFound, RunErrorKind::NotFound),
        (FusionError::RateLimited, RunErrorKind::RateLimited),
        (
            FusionError::Unavailable { status: 502 },
            RunErrorKind::Unreachable,
        ),
        (
            FusionError::Upstream { status: 400 },
            RunErrorKind::Unreachable,
        ),
        (FusionError::Transport, RunErrorKind::Unreachable),
        (FusionError::Decode("x"), RunErrorKind::Internal),
    ] {
        assert_eq!(failure_kind(&error.clone().into()), kind, "{error:?}");
    }
}

#[test]
fn telemetry_names_only_the_kind_of_a_failure() {
    assert_eq!(
        fusion_error_kind(&FusionError::TooLarge.into()),
        "too_large"
    );
    assert_eq!(
        fusion_error_kind(&FusionError::NoStorage.into()),
        "no_storage"
    );
    assert_eq!(
        fusion_error_kind(&FusionError::Transport.into()),
        "autodesk"
    );
    assert_eq!(
        fusion_error_kind(&ImportError::NotReady("a reason")),
        "not_ready"
    );
}
