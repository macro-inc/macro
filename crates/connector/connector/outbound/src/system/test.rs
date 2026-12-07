use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use connector_core::ports::outbound::{Clock, Ids};

use super::{OsIds, SystemClock};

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
    connector_testkit::contracts::ids(&OsIds);
}

#[test]
fn connection_ids_are_uuid_v7_and_tokens_carry_the_bytes_asked_for() {
    let id = OsIds.connection_id();
    let uuid = macro_uuid::string_to_uuid(&id.0).unwrap();
    assert_eq!(uuid.get_version_num(), 7);

    let session = OsIds.session_id();
    let random = session.0.strip_prefix("sess_").unwrap();
    assert_eq!(URL_SAFE_NO_PAD.decode(random).unwrap().len(), 32);

    for bytes in [1, 16, 33] {
        let token = OsIds.token(bytes);
        assert_eq!(URL_SAFE_NO_PAD.decode(token).unwrap().len(), bytes);
    }
}
