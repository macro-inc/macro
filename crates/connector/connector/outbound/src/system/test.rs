use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use connector_core::ports::outbound::{Clock, Ids};

use connector_core::conventions::{oauth_state, session_of_state};

use super::{OsIds, SessionPrefix, SystemClock};

#[test]
fn passes_the_clock_contract() {
    connector_testkit::contracts::clock(&SystemClock::default());
}

#[test]
fn never_goes_back_from_a_later_reading() {
    let clock = SystemClock::default();
    let now = clock.now();
    clock
        .latest
        .store(now + 1_000, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(clock.now(), now + 1_000);
}

#[test]
fn passes_the_ids_contract() {
    connector_testkit::contracts::ids(&OsIds::default());
}

#[test]
fn connection_ids_are_uuid_v7_and_tokens_carry_the_bytes_asked_for() {
    let ids = OsIds::default();
    let id = ids.connection_id();
    let uuid = macro_uuid::string_to_uuid(&id.0).unwrap();
    assert_eq!(uuid.get_version_num(), 7);

    let session = ids.session_id();
    let random = session.0.strip_prefix("sess_").unwrap();
    assert_eq!(URL_SAFE_NO_PAD.decode(random).unwrap().len(), 32);

    for bytes in [1, 16, 33] {
        let token = ids.token(bytes);
        assert_eq!(URL_SAFE_NO_PAD.decode(token).unwrap().len(), bytes);
    }
}

fn prefix(text: &str) -> SessionPrefix {
    SessionPrefix::try_from(text.to_owned()).unwrap()
}

#[test]
fn a_prefixed_adapter_passes_the_ids_contract() {
    connector_testkit::contracts::ids(&OsIds::with_session_prefix(prefix("lcl-eric_1")));
}

#[test]
fn a_prefix_starts_every_session_id_and_state_and_the_state_still_names_the_session() {
    let ids = OsIds::with_session_prefix(prefix("lcl-eric_1"));
    let session = ids.session_id();
    let random = session.0.strip_prefix("lcl-eric_1sess_").unwrap();
    assert_eq!(URL_SAFE_NO_PAD.decode(random).unwrap().len(), 32);

    let state = oauth_state(&session, &ids);
    assert!(state.starts_with("lcl-eric_1sess_"), "{state}");
    assert_eq!(session_of_state(&state), Some(session));
}

#[test]
fn a_prefix_is_url_safe_with_no_dot_and_bounded() {
    for good in ["a", "Z9", "lcl-eric_1", &"x".repeat(32)] {
        assert_eq!(prefix(good).as_str(), good);
    }
    for bad in [
        "",
        "a.b",
        ".",
        "a b",
        "a/b",
        "é",
        "a~b",
        "a%2e",
        &"x".repeat(33),
    ] {
        assert!(
            SessionPrefix::try_from(bad.to_owned()).is_err(),
            "{bad:?} was accepted"
        );
    }
}
