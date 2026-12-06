use super::*;

#[test]
fn the_email_family_is_consumed_only_once_switched_on() {
    let switches = StreamSwitches::default();
    assert!(!switches.consumes("macro.email"));
    assert!(switches.consumes("macro.document"));

    assert!(!switches.set_email(true));
    assert!(switches.consumes("macro.email"));
    assert!(switches.set_email(false));
    assert!(!switches.consumes("macro.email"));
}
