use connector_core::conventions::{oauth_state, session_of_state};
use connector_core::ports::outbound::Ids;

use super::{CallbackForward, ForwardedIds};
use crate::system::OsIds;

fn forward(text: &str) -> CallbackForward {
    CallbackForward::try_from(text.to_owned()).unwrap()
}

#[test]
fn a_forward_parses_key_and_port() {
    let f = forward("bigpickle:8443");
    assert_eq!((f.key(), f.port()), ("bigpickle", 8443));
    assert_eq!(f.prefix(), "fwd.bigpickle.8443.");
    for good in [
        "localhost:1",
        "a:65535",
        "k9:80",
        &format!("{}:1", "x".repeat(32)),
    ] {
        assert!(
            CallbackForward::try_from(good.to_owned()).is_ok(),
            "{good:?}"
        );
    }
}

#[test]
fn a_bad_forward_is_refused() {
    for bad in [
        "",
        "bigpickle",
        "bigpickle:",
        ":8443",
        "BigPickle:8443",
        "big-pickle:8443",
        "big.pickle:8443",
        "bigpickle:0",
        "bigpickle:08443",
        "bigpickle:65536",
        "bigpickle:123456",
        "bigpickle:84a3",
        "bigpickle:8443 ",
        "bigpickle:8443:1",
        "bigpickle:+8443",
        &format!("{}:1", "x".repeat(33)),
    ] {
        assert!(
            CallbackForward::try_from(bad.to_owned()).is_err(),
            "{bad:?} was accepted"
        );
    }
}

#[test]
fn forwarded_ids_pass_the_ids_contract() {
    connector_testkit::contracts::ids(&ForwardedIds::new(
        OsIds::default(),
        &forward("bigpickle:8443"),
    ));
}

#[test]
fn every_state_starts_with_the_forward_and_still_names_its_session() {
    let ids = ForwardedIds::new(OsIds::default(), &forward("localhost:18080"));
    let session = ids.session_id();
    assert!(
        session.0.starts_with("fwd.localhost.18080.sess_"),
        "{session:?}"
    );
    let state = oauth_state(&session, &ids);
    assert!(state.starts_with("fwd.localhost.18080.sess_"), "{state}");
    assert_eq!(session_of_state(&state), Some(session));
}

#[test]
fn off_by_default() {
    assert!(OsIds::default().session_id().0.starts_with("sess_"));
}
