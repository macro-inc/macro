use super::*;
use crate::domain::models::ConnectorId;
use crate::inbound::test_support::user;
use std::sync::Mutex;

/// A hook that records each change it is given under `name`.
fn recording(
    name: &'static str,
    log: &Arc<Mutex<Vec<(&'static str, ConnectorKey)>>>,
) -> ConnectorHook {
    let log = log.clone();
    Arc::new(move |change: ConnectorChange| {
        log.lock().unwrap().push((name, change.key));
        Box::pin(async {})
    })
}

#[tokio::test]
async fn each_of_runs_every_hook_in_turn() {
    let log = Arc::new(Mutex::new(Vec::new()));
    let hook = each_of(vec![recording("first", &log), recording("second", &log)]);
    let key = ConnectorKey::App(ConnectorId::parse("granola").unwrap());

    fire(Some(&hook), &user("owner"), std::slice::from_ref(&key)).await;

    assert_eq!(
        *log.lock().unwrap(),
        vec![("first", key.clone()), ("second", key)]
    );
}

#[test]
fn a_declined_authorization_is_rejected_and_other_codes_fail() {
    assert_eq!(
        ended_with(Some("denied")),
        (ConnectOutcome::Rejected, "access_denied")
    );
    assert_eq!(
        ended_with(Some("access_denied")),
        (ConnectOutcome::Rejected, "access_denied")
    );
    assert_eq!(
        ended_with(Some("server_error")),
        (ConnectOutcome::Failed, "server_error")
    );
}

#[test]
fn vendor_text_never_becomes_a_reason() {
    for code in [
        None,
        Some(""),
        Some("Server Error"),
        Some("token_expired: refresh rejected"),
        Some("a_very_long_error_code_that_goes_on_and_on"),
    ] {
        assert_eq!(
            ended_with(code),
            (ConnectOutcome::Failed, "error"),
            "{code:?}"
        );
    }
}

#[test]
fn only_a_usable_connection_is_connected() {
    assert_eq!(
        recorded(Status::Connected),
        (ConnectOutcome::Connected, None)
    );
    assert_eq!(
        recorded(Status::Disabled),
        (ConnectOutcome::Failed, Some("disabled"))
    );
    assert_eq!(
        recorded(Status::NeedsReauth),
        (ConnectOutcome::Failed, Some("needs_reauth"))
    );
    assert_eq!(
        recorded(Status::NotConnected),
        (ConnectOutcome::Failed, Some("not_recorded"))
    );
}
