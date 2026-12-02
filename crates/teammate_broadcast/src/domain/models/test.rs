use super::*;

#[test]
fn senders_must_be_staff_and_present() {
    let senders = Senders::parse(" macro|ops@macro.com , macro|lead@macro.com").unwrap();
    assert!(senders.allows(&MacroUserIdStr::try_from("macro|lead@macro.com".to_owned()).unwrap()));
    assert!(
        !senders.allows(&MacroUserIdStr::try_from("macro|other@macro.com".to_owned()).unwrap())
    );

    assert_eq!(Senders::parse(" , "), Err(SendersError::Empty));
    assert_eq!(
        Senders::parse("macro|ops@macro.com,macro|kim@agents.macro.invalid"),
        Err(SendersError::NotStaff(
            "macro|kim@agents.macro.invalid".to_owned()
        ))
    );
    assert!(matches!(
        Senders::parse("not a user"),
        Err(SendersError::NotAUserId(_))
    ));
}

#[test]
fn a_notice_needs_text_and_filters_need_values() {
    let notice = |text: &str, targets: Targets| NewBroadcast {
        kind: BroadcastKind::Notice,
        text: text.to_owned(),
        targets,
    };

    assert_eq!(
        notice("  ", Targets::default()).invalid(),
        Some("a notice needs text")
    );
    assert_eq!(notice("Read this", Targets::default()).invalid(), None);
    assert_eq!(
        notice(
            "Read this",
            Targets {
                teams: Some(vec![]),
                ..Targets::default()
            }
        )
        .invalid(),
        Some("a target filter that is given must list at least one value")
    );
    assert_eq!(
        notice(&"x".repeat(4001), Targets::default()).invalid(),
        Some("text is longer than 4000 characters")
    );

    let stop = NewBroadcast {
        kind: BroadcastKind::Stop,
        text: String::new(),
        targets: Targets::default(),
    };
    assert_eq!(stop.invalid(), None);
}

#[test]
fn the_wire_shape_is_camel_case_and_strict() {
    let parsed: NewBroadcast = serde_json::from_str(
        r#"{"kind":"stop","targets":{"channels":["dev"],"runtimeVersions":["3.1.0"]}}"#,
    )
    .unwrap();
    assert_eq!(parsed.kind, BroadcastKind::Stop);
    assert_eq!(parsed.targets.channels, Some(vec!["dev".to_owned()]));
    assert_eq!(
        parsed.targets.runtime_versions,
        Some(vec!["3.1.0".to_owned()])
    );

    assert!(serde_json::from_str::<NewBroadcast>(r#"{"kind":"stop","env":"prod"}"#).is_err());
    assert!(serde_json::from_str::<NewBroadcast>(r#"{"kind":"halt"}"#).is_err());
}
