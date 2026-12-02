use super::*;

fn message(id: &str, kind: BroadcastKind, text: &str, targets: Targets) -> NewBroadcast {
    NewBroadcast {
        id: MessageId::try_from(id.to_owned()).unwrap(),
        kind,
        text: text.to_owned(),
        targets,
        source: Source {
            commit: "0123456789abcdef0123456789abcdef01234567".to_owned(),
            pr: None,
            author: "ops".to_owned(),
        },
    }
}

#[test]
fn an_id_is_its_file_name_and_the_source_a_full_commit() {
    let valid = |id: &str| MessageId::try_from(id.to_owned()).is_ok();
    assert!(valid("0001-incident"));
    assert!(!valid("1-incident"));
    assert!(!valid("0001-Incident"));
    assert!(!valid("0001-"));
    assert!(!valid("0001_incident"));

    let mut short = message("0001-incident", BroadcastKind::Stop, "", Targets::default());
    short.source.commit = "0123abc".to_owned();
    assert_eq!(
        short.invalid(),
        Some("source.commit must be a full commit SHA")
    );
}

#[test]
fn the_hash_covers_what_it_says_not_where_it_came_from() {
    let first = message(
        "0001-incident",
        BroadcastKind::Notice,
        "Read this",
        Targets::default(),
    );
    let mut resent = first.clone();
    resent.source.commit = "f".repeat(40);
    assert_eq!(
        first.content_sha256().unwrap(),
        resent.content_sha256().unwrap()
    );
    let changed = message(
        "0001-incident",
        BroadcastKind::Notice,
        "Read that",
        Targets::default(),
    );
    assert_ne!(
        first.content_sha256().unwrap(),
        changed.content_sha256().unwrap()
    );
}

#[test]
fn a_notice_needs_text_and_filters_need_values() {
    let notice = |text: &str, targets: Targets| {
        message("0001-incident", BroadcastKind::Notice, text, targets)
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

    let stop = message("0001-incident", BroadcastKind::Stop, "", Targets::default());
    assert_eq!(stop.invalid(), None);
}

#[test]
fn the_wire_shape_is_camel_case_and_strict() {
    let parsed: NewBroadcast = serde_json::from_str(
        r#"{"id":"0002-pause","kind":"stop","targets":{"channels":["dev"],"runtimeVersions":["3.1.0"]},
            "source":{"commit":"0123456789abcdef0123456789abcdef01234567","pr":7,"author":"ops"}}"#,
    )
    .unwrap();
    assert_eq!(parsed.kind, BroadcastKind::Stop);
    assert_eq!(parsed.targets.channels, Some(vec!["dev".to_owned()]));
    assert_eq!(
        parsed.targets.runtime_versions,
        Some(vec!["3.1.0".to_owned()])
    );

    assert_eq!(parsed.source.pr, Some(7));

    // The environment is chosen by which harness CI calls, never sent.
    let source = r#""source":{"commit":"0123456789abcdef0123456789abcdef01234567","pr":null,"author":"ops"}"#;
    assert!(
        serde_json::from_str::<NewBroadcast>(&format!(
            r#"{{"id":"0002-pause","kind":"stop","targets":{{"environment":"prod"}},{source}}}"#
        ))
        .is_err()
    );
    assert!(
        serde_json::from_str::<NewBroadcast>(&format!(
            r#"{{"id":"0002-pause","kind":"halt",{source}}}"#
        ))
        .is_err()
    );
    assert!(serde_json::from_str::<NewBroadcast>(r#"{"id":"0002-pause","kind":"stop"}"#).is_err());
}
