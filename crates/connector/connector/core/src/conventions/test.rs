use super::*;
use crate::model::ConnectionId;

struct FixedIds;

impl Ids for FixedIds {
    fn connection_id(&self) -> ConnectionId {
        ConnectionId("conn_x".to_owned())
    }
    fn session_id(&self) -> SessionId {
        SessionId("sess_x".to_owned())
    }
    fn token(&self, bytes: usize) -> String {
        "r".repeat(bytes)
    }
}

#[test]
fn a_state_names_its_session() {
    let session = SessionId("sess_abc".to_owned());
    let state = oauth_state(&session, &FixedIds);
    assert!(state.starts_with("sess_abc."));
    assert!(state.len() >= "sess_abc.".len() + STATE_ENTROPY_BYTES);
    assert_eq!(session_of_state(&state), Some(session));
}

#[test]
fn a_state_without_both_parts_names_no_session() {
    for bad in ["", "sess_abc", "sess_abc.", ".random", "."] {
        assert_eq!(session_of_state(bad), None, "{bad:?}");
    }
}

#[test]
fn the_issuing_client_rides_in_the_config() {
    let mut base = ConnectionConfig::default();
    base.0.insert("shop".to_owned(), "acme".to_owned());
    let client = ClientId("app-retired-1".to_owned());
    let with = with_issuing_client(&base, Some(&client));
    assert_eq!(issuing_client(&with), Some(client));
    assert_eq!(with.0.get("shop").map(String::as_str), Some("acme"));
    assert_eq!(with_issuing_client(&base, None), base);
    assert_eq!(issuing_client(&base), None);
}

#[test]
fn a_session_tag_is_short_stable_and_not_the_id() {
    let id = SessionId("sess_abc".to_owned());
    let tag = session_tag(&id);
    assert_eq!(tag.len(), 8);
    assert_eq!(tag, session_tag(&id));
    assert!(!tag.contains("sess_abc"));
    assert_ne!(tag, session_tag(&SessionId("sess_abd".to_owned())));
}
