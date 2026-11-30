use serde_json::json;

use super::failure_message;

#[test]
fn a_string_detail_follows_the_generic_message() {
    assert_eq!(
        failure_message(
            "Internal error",
            Some(&json!("model provider `M` not found"))
        ),
        "Internal error: model provider `M` not found"
    );
}

#[test]
fn an_object_detail_is_read_from_details_then_message() {
    assert_eq!(
        failure_message(
            "Internal error",
            Some(&json!({"details": "sandbox mode not allowed", "message": "ignored"}))
        ),
        "Internal error: sandbox mode not allowed"
    );
    assert_eq!(
        failure_message("Internal error", Some(&json!({"message": "auth failed"}))),
        "Internal error: auth failed"
    );
}

#[test]
fn a_notice_keeps_the_message_alone() {
    let notice = json!({
        "kind": "prompt_not_delivered",
        "title": "Message not delivered",
        "body": "Send it again."
    });
    assert_eq!(
        failure_message("the prompt was stopped", Some(&notice)),
        "the prompt was stopped"
    );
}

#[test]
fn nothing_readable_adds_nothing() {
    for data in [
        None,
        Some(json!(null)),
        Some(json!(42)),
        Some(json!("  ")),
        Some(json!({"code": 7})),
        Some(json!("Credit balance is too low")),
    ] {
        assert_eq!(
            failure_message("Internal error: Credit balance is too low", data.as_ref()),
            "Internal error: Credit balance is too low"
        );
    }
}

#[test]
fn an_empty_message_reads_as_the_detail() {
    assert_eq!(failure_message("", Some(&json!("boom"))), "boom");
}

#[test]
fn a_long_detail_is_cut_on_a_character_boundary() {
    let detail = "é".repeat(super::MAX_FAILURE_DETAIL_CHARS + 10);
    let message = failure_message("Internal error", Some(&json!(detail)));
    assert!(message.ends_with('…'));
    assert_eq!(
        message.chars().count(),
        "Internal error: ".chars().count() + super::MAX_FAILURE_DETAIL_CHARS + 1
    );
}

#[test]
fn a_detail_that_repeats_the_message_stands_alone() {
    assert_eq!(
        failure_message(
            "Internal error",
            Some(&json!("Internal error: quota exceeded"))
        ),
        "Internal error: quota exceeded"
    );
}
