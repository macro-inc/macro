use connector_core::model::{ConnectionId, Event, Secret};
use macro_user_id::user_id::MacroUserIdStr;

use super::{MAX_SKEW_SECS, VerifyError, sign, verify_event};

const NOW: u64 = 1_800_000_000;

fn secret() -> Secret {
    Secret("whsec-fake-for-tests".into())
}

fn event() -> Event {
    Event::Disconnected {
        user: MacroUserIdStr::try_from_email("ada@example.com").expect("a user"),
        connection: ConnectionId("conn-1".into()),
        revoke: Some(connector_core::model::RevokeOutcome::Revoked),
    }
}

fn body() -> Vec<u8> {
    serde_json::to_vec(&event()).expect("json")
}

/// What the service sends is what the receiver accepts: the signature is
/// the outbound adapter's own.
#[test]
fn a_delivery_signed_by_the_service_verifies() {
    let body = body();
    let signature = connector_outbound::events::signature(&secret(), NOW, &body).expect("signs");
    assert_eq!(
        sign(&secret(), NOW, &body).as_deref(),
        Some(signature.as_str())
    );
    let got = verify_event(&secret(), &NOW.to_string(), &body, &signature, NOW + 10);
    assert_eq!(got, Ok(event()));
}

#[test]
fn a_changed_body_timestamp_secret_or_signature_is_refused() {
    let body = body();
    let good = sign(&secret(), NOW, &body).expect("signs");
    let ts = NOW.to_string();

    let mut changed = body.clone();
    changed.push(b' ');
    assert_eq!(
        verify_event(&secret(), &ts, &changed, &good, NOW),
        Err(VerifyError::Signature)
    );
    assert_eq!(
        verify_event(&secret(), &(NOW - 1).to_string(), &body, &good, NOW),
        Err(VerifyError::Signature)
    );
    assert_eq!(
        verify_event(&Secret("another".into()), &ts, &body, &good, NOW),
        Err(VerifyError::Signature)
    );
    for bad in [
        "",
        "v1=",
        &good[3..],
        &good.to_uppercase(),
        &good.replace("v1=", "v2="),
        &format!("{good}0"),
    ] {
        assert_eq!(
            verify_event(&secret(), &ts, &body, bad, NOW),
            Err(VerifyError::Signature),
            "{bad}"
        );
    }
}

#[test]
fn a_timestamp_out_of_skew_or_not_seconds_is_refused() {
    let body = body();
    let at = |ts: u64| sign(&secret(), ts, &body).expect("signs");
    let old = NOW - MAX_SKEW_SECS - 1;
    assert_eq!(
        verify_event(&secret(), &old.to_string(), &body, &at(old), NOW),
        Err(VerifyError::Stale)
    );
    let ahead = NOW + MAX_SKEW_SECS + 1;
    assert_eq!(
        verify_event(&secret(), &ahead.to_string(), &body, &at(ahead), NOW),
        Err(VerifyError::Stale)
    );
    let edge = NOW - MAX_SKEW_SECS;
    assert!(verify_event(&secret(), &edge.to_string(), &body, &at(edge), NOW).is_ok());
    for ts in ["", "-1", "1.5", "soon", "18446744073709551616"] {
        assert_eq!(
            verify_event(&secret(), ts, &body, &at(NOW), NOW),
            Err(VerifyError::Timestamp),
            "{ts}"
        );
    }
}

#[test]
fn a_signed_body_that_is_not_an_event_is_refused() {
    let body = br#"{"Unknown":{}}"#;
    let signature = sign(&secret(), NOW, body).expect("signs");
    assert_eq!(
        verify_event(&secret(), &NOW.to_string(), body, &signature, NOW),
        Err(VerifyError::Body)
    );
}
