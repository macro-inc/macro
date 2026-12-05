use std::time::Duration;

use super::*;

#[test]
fn rate_limits_use_queue_routing_policy() {
    let provider_rate_limit = EmailApiError::RateLimited {
        retry_after: Some(Duration::from_secs(30)),
        origin: email_api_client::domain::models::RateLimitOrigin::Provider { concurrency: false },
    };

    assert_eq!(error_policy(&provider_rate_limit), ErrorPolicy::RateLimited);
    assert_eq!(rate_limit_route(false), RateLimitRoute::EnqueueRetry);
    assert_eq!(rate_limit_route(true), RateLimitRoute::RedeliverAfterDelay);
    assert!(matches!(
        processing_error(provider_rate_limit.clone(), false),
        ProcessingError::NonRetryable(DetailedError {
            reason: FailureReason::GmailApiRateLimited,
            ..
        })
    ));
    assert!(matches!(
        processing_error(provider_rate_limit, true),
        ProcessingError::Retryable(DetailedError {
            reason: FailureReason::GmailApiRateLimited,
            ..
        })
    ));
}

#[test]
fn transient_failures_are_deferred_like_rate_limits() {
    let error = EmailApiError::Transient {
        message: "provider unavailable".to_string(),
    };

    assert_eq!(error_policy(&error), ErrorPolicy::Retry);
    // Moved to the retry queue from the primary worker, redelivered there.
    assert!(matches!(
        processing_error(error.clone(), false),
        ProcessingError::NonRetryable(DetailedError {
            reason: FailureReason::GmailApiUnavailable,
            ..
        })
    ));
    assert!(matches!(
        processing_error(error, true),
        ProcessingError::Retryable(DetailedError {
            reason: FailureReason::GmailApiUnavailable,
            ..
        })
    ));
}

#[test]
fn modify_message_labels_permanent_failures_are_terminal_and_require_revert() {
    let error = EmailApiError::Permanent {
        message: "invalid label mutation".to_string(),
    };

    assert!(is_permanent_mutation_error(&error));
    assert!(matches!(
        processing_error(error, false),
        ProcessingError::NonRetryable(DetailedError {
            reason: FailureReason::GmailApiFailed,
            ..
        })
    ));
}

#[test]
fn not_found_is_success_for_delete_label() {
    assert!(is_delete_label_success(&EmailApiError::NotFound));
    assert!(!is_delete_label_success(&EmailApiError::Forbidden));
}

#[test]
fn modify_message_labels_rate_limited_and_transient_failures_do_not_revert() {
    assert!(!is_permanent_mutation_error(&EmailApiError::RateLimited {
        retry_after: None,
        origin: email_api_client::domain::models::RateLimitOrigin::Provider { concurrency: false },
    }));
    assert!(!is_permanent_mutation_error(&EmailApiError::Transient {
        message: "timeout".to_string(),
    }));
}

#[test]
fn a_retry_waits_what_the_refusal_asked_and_a_jittered_backoff_capped_at_a_minute() {
    let secs = Duration::from_secs;
    let ms = Duration::from_millis;
    // The first retry waits half a second to a second.
    assert_eq!(retry_delay(None, 1, 0.0), ms(500));
    assert_eq!(retry_delay(None, 1, 1.0), secs(1));
    // Each later one doubles.
    assert_eq!(retry_delay(None, 3, 0.0), secs(2));
    assert_eq!(retry_delay(None, 3, 1.0), secs(4));
    // Never sooner than the refusal asked, still spread.
    assert_eq!(retry_delay(Some(secs(8)), 1, 0.0), secs(8));
    assert_eq!(retry_delay(Some(secs(8)), 1, 1.0), ms(8_500));
    // Capped near a minute, however many attempts or whatever was asked.
    assert_eq!(retry_delay(None, 7, 0.0), secs(30));
    assert_eq!(retry_delay(None, 7, 1.0), secs(60));
    assert_eq!(retry_delay(None, u32::MAX, 1.0), secs(60));
    assert_eq!(retry_delay(Some(secs(90)), 1, 0.5), secs(60));
    assert_eq!(retry_delay(None, 0, 2.0), secs(1));
    assert_eq!(retry_delay(Some(Duration::MAX), 3, 1.0), secs(60));
}
