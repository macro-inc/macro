use super::*;

#[test]
fn a_receiver_is_a_class_and_an_id() {
    assert_eq!(
        SdkReceiver::parse("Task;id=0b5a-11_x"),
        Some(SdkReceiver {
            class: "Task".into(),
            id: "0b5a-11_x".into()
        })
    );
    for invalid in [
        "",
        "Task",
        "Task;id=",
        "task;id=1",
        "Task;id=1;x=2",
        "Task ;id=1",
        "Task;id=a/b",
        "Ta-sk;id=1",
    ] {
        assert_eq!(SdkReceiver::parse(invalid), None, "{invalid}");
    }
    assert_eq!(
        SdkReceiver::parse(&format!("Task;id={}", "a".repeat(129))),
        None
    );
}
