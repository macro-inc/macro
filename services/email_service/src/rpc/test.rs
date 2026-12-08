//! A draft's outcome and failures in the RPC's terms: each skip reason
//! keeps its meaning, and a failure answers its code without quoting mail.

use email_core::draft_reply::{DraftReplyError, DraftReplyOutcome, SavedReplyDraft, SkipReason};
use email_service_rpc::ErrorCode;
use email_service_rpc::api::{DraftAheadOutcome, DraftSkipReason};
use macro_env::Environment;
use uuid::Uuid;

use super::{draft_error, draft_outcome, listen_port};

#[test]
fn deployed_rpc_listen_port_is_8448() {
    assert_eq!(listen_port(Environment::Develop).unwrap(), 8448);
    assert_eq!(listen_port(Environment::Production).unwrap(), 8448);
}

#[test]
fn every_draft_outcome_keeps_its_meaning() {
    let draft_id = Uuid::now_v7();
    assert_eq!(
        draft_outcome(DraftReplyOutcome::Created(SavedReplyDraft {
            draft_id,
            thread_id: Uuid::now_v7(),
        }))
        .unwrap(),
        DraftAheadOutcome::Created { draft_id }
    );
    assert_eq!(
        draft_outcome(DraftReplyOutcome::Existing { draft_id: None }).unwrap(),
        DraftAheadOutcome::Existing { draft_id: None }
    );
    for (reason, expected) in [
        (SkipReason::AheadOff, DraftSkipReason::AheadOff),
        (SkipReason::DailyCap, DraftSkipReason::DailyCap),
        (SkipReason::ThreadHasDraft, DraftSkipReason::ThreadHasDraft),
    ] {
        assert_eq!(
            draft_outcome(DraftReplyOutcome::Skipped(reason)).unwrap(),
            DraftAheadOutcome::Skipped(expected)
        );
    }
    let rewritten = draft_outcome(DraftReplyOutcome::Rewritten("secret reply".to_owned()))
        .expect_err("draft-ahead never produces an inline rewrite");
    assert_eq!(rewritten.code, ErrorCode::Internal);
    assert_eq!(rewritten.message, "internal");
}

#[test]
fn a_draft_failure_answers_its_code() {
    for (error, code) in [
        (DraftReplyError::InvalidInput, ErrorCode::InvalidRequest),
        (DraftReplyError::Disabled, ErrorCode::Forbidden),
        (DraftReplyError::ThreadNotFound, ErrorCode::NotFound),
        (DraftReplyError::NothingToReply, ErrorCode::Refused),
        (DraftReplyError::Refused, ErrorCode::Refused),
        (
            DraftReplyError::UsageLimit {
                code: "limit".to_owned(),
                message: "out of credits".to_owned(),
            },
            ErrorCode::LimitReached,
        ),
        (DraftReplyError::BillingUnavailable, ErrorCode::Unavailable),
        (DraftReplyError::Timeout, ErrorCode::Unavailable),
    ] {
        assert_eq!(draft_error(error).code, code);
    }
    let internal = draft_error(DraftReplyError::Internal(rootcause::report!(
        "the draft quoted secret mail"
    )));
    assert_eq!(internal.code, ErrorCode::Internal);
    assert_eq!(internal.message, "internal");
}
