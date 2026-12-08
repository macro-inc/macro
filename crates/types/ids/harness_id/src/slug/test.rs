use super::*;

#[test]
fn parses_every_stored_spelling_and_round_trips() {
    let stored = [
        ("cursor", HarnessSlug::Cursor),
        ("codex-cloud", HarnessSlug::CodexCloud),
        ("in-memory", HarnessSlug::InMemory),
        ("macro-inmem", HarnessSlug::MacroInMemory),
        ("macrod", HarnessSlug::Macrod),
        (
            "opencode",
            HarnessSlug::SelfHosted(SelfHostedHarnessName("opencode".to_owned())),
        ),
    ];
    for (value, expected) in stored {
        let parsed = HarnessSlug::parse(value).expect("a stored slug parses");
        assert_eq!(parsed, expected);
        assert_eq!(parsed.as_str(), value);
    }
}

#[test]
fn rejects_a_blank_slug() {
    assert_eq!(
        HarnessSlug::parse(" ").unwrap_err().to_string(),
        "blank harness slug \" \""
    );
    assert!(HarnessSlug::parse("").is_err());
}
