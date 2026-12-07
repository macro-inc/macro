use connector_core::model::{ConnectionId, Event, Secret};
use macro_user_id::user_id::MacroUserIdStr;

use super::{
    Delivery, MAX_SKEW_SECS, Verified, VerifyError, sign, sign_delivery, verify_delivery,
    verify_event,
};

const NOW: u64 = 1_800_000_000;
const ID: &str = "0190a000-0000-7000-8000-000000000001";
const SEQ: u64 = 41;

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

/// A delivery's header values (owned) for `id`, `seq` and `ts`, signed as
/// the service signs.
struct Headers {
    id: String,
    seq: String,
    ts: String,
    sig: String,
}

fn signed(id: &str, seq: u64, ts: u64, body: &[u8]) -> Headers {
    Headers {
        id: id.into(),
        seq: seq.to_string(),
        ts: ts.to_string(),
        sig: sign_delivery(&secret(), id, seq, ts, body).expect("signs"),
    }
}

fn check(h: &Headers, body: &[u8], now: u64) -> Result<Verified, VerifyError> {
    verify_delivery(
        &secret(),
        &Delivery {
            event_id: &h.id,
            sequence: &h.seq,
            timestamp: &h.ts,
            signature: &h.sig,
            body,
        },
        now,
    )
}

/// What the service sends is what the receiver accepts: the signature is
/// the outbound adapter's own.
#[test]
fn a_delivery_signed_by_the_service_verifies() {
    let body = body();
    let signature =
        connector_outbound::events::signature(&secret(), ID, SEQ, NOW, &body).expect("signs");
    let h = signed(ID, SEQ, NOW, &body);
    assert_eq!(h.sig, signature);
    assert!(h.sig.starts_with("v2="));
    assert_eq!(
        check(&h, &body, NOW + 10),
        Ok(Verified {
            event: event(),
            event_id: ID.into(),
            sequence: SEQ,
        })
    );
}

/// A captured delivery replayed under a fresh event ID (to slip past the
/// receiver's dedupe) or a later sequence doesn't verify.
#[test]
fn a_replay_under_another_id_or_sequence_is_refused() {
    let body = body();
    let captured = signed(ID, SEQ, NOW, &body);
    let fresh_id = Headers {
        id: "0190a000-0000-7000-8000-000000000002".into(),
        ..signed(ID, SEQ, NOW, &body)
    };
    assert_eq!(check(&fresh_id, &body, NOW), Err(VerifyError::Signature));
    let later = Headers {
        seq: (SEQ + 100).to_string(),
        ..signed(ID, SEQ, NOW, &body)
    };
    assert_eq!(check(&later, &body, NOW), Err(VerifyError::Signature));
    // The same ID again verifies: the receiver's dedupe drops it.
    assert!(check(&captured, &body, NOW + 60).is_ok());
}

#[test]
fn a_changed_body_timestamp_secret_or_signature_is_refused() {
    let body = body();
    let good = signed(ID, SEQ, NOW, &body);

    let mut changed = body.clone();
    changed.push(b' ');
    assert_eq!(check(&good, &changed, NOW), Err(VerifyError::Signature));
    let earlier = Headers {
        ts: (NOW - 1).to_string(),
        ..signed(ID, SEQ, NOW, &body)
    };
    assert_eq!(check(&earlier, &body, NOW), Err(VerifyError::Signature));
    let other_secret = verify_delivery(
        &Secret("another".into()),
        &Delivery {
            event_id: &good.id,
            sequence: &good.seq,
            timestamp: &good.ts,
            signature: &good.sig,
            body: &body,
        },
        NOW,
    );
    assert_eq!(other_secret, Err(VerifyError::Signature));
    let v1 = sign(&secret(), NOW, &body).expect("signs");
    for bad in [
        String::new(),
        "v2=".into(),
        good.sig[3..].to_owned(),
        good.sig.to_uppercase(),
        good.sig.replace("v2=", "v1="),
        format!("{}0", good.sig),
        v1,
    ] {
        let h = Headers {
            sig: bad.clone(),
            ..signed(ID, SEQ, NOW, &body)
        };
        assert_eq!(check(&h, &body, NOW), Err(VerifyError::Signature), "{bad}");
    }
}

#[test]
fn a_timestamp_out_of_skew_or_a_bad_header_is_refused() {
    let body = body();
    let old = NOW - MAX_SKEW_SECS - 1;
    assert_eq!(
        check(&signed(ID, SEQ, old, &body), &body, NOW),
        Err(VerifyError::Stale)
    );
    let ahead = NOW + MAX_SKEW_SECS + 1;
    assert_eq!(
        check(&signed(ID, SEQ, ahead, &body), &body, NOW),
        Err(VerifyError::Stale)
    );
    let edge = NOW - MAX_SKEW_SECS;
    assert!(check(&signed(ID, SEQ, edge, &body), &body, NOW).is_ok());
    for ts in ["", "-1", "1.5", "soon", "18446744073709551616"] {
        let h = Headers {
            ts: ts.into(),
            ..signed(ID, SEQ, NOW, &body)
        };
        assert_eq!(check(&h, &body, NOW), Err(VerifyError::Timestamp), "{ts}");
    }
    for seq in ["", "-1", "x", "1.0"] {
        let h = Headers {
            seq: seq.into(),
            ..signed(ID, SEQ, NOW, &body)
        };
        assert_eq!(check(&h, &body, NOW), Err(VerifyError::Signature), "{seq}");
    }
}

#[test]
fn a_signed_body_that_is_not_an_event_is_refused() {
    let body = br#"{"Unknown":{}}"#;
    assert_eq!(
        check(&signed(ID, SEQ, NOW, body), body, NOW),
        Err(VerifyError::Body)
    );
}

/// The old scheme, until Macro's receiver switches: still checks what it
/// checked.
#[test]
fn the_v1_check_still_verifies_v1() {
    let body = body();
    let v1 = sign(&secret(), NOW, &body).expect("signs");
    assert_eq!(
        verify_event(&secret(), &NOW.to_string(), &body, &v1, NOW),
        Ok(event())
    );
}
