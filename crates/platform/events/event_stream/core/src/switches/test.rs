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

#[test]
fn enabled_topics_leave_out_the_families_switched_off() {
    let switches = StreamSwitches::default();
    let all = ["macro.documents", "macro.email", "macro.calendar"];
    assert_eq!(
        switches.enabled(&all),
        vec!["macro.documents", "macro.calendar"]
    );

    switches.set_email(true);
    assert_eq!(switches.enabled(&all), all.to_vec());
}
