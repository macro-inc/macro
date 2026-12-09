use super::*;

fn parse(raw: &str) -> Result<Option<String>, InvalidSenderName> {
    SenderDisplayName::parse(raw).map(|name| name.map(SenderDisplayName::into_string))
}

#[test]
fn a_name_is_trimmed_and_a_blank_name_is_none() {
    assert_eq!(parse("  Ada Lovelace \t"), Ok(Some("Ada Lovelace".into())));
    assert_eq!(parse(""), Ok(None));
    assert_eq!(parse(" \t "), Ok(None));
}

#[test]
fn unicode_quotes_and_commas_are_kept() {
    for name in ["Zoë Ångström", "山田 太郎", "O'Brien, \"Pat\"", "Ana 😀"] {
        assert_eq!(parse(name), Ok(Some(name.into())));
    }
}

#[test]
fn line_breaks_and_control_characters_are_refused() {
    for name in [
        "Ada\r\nBcc: victim@example.com",
        "Ada\nLovelace",
        "Ada\rLovelace",
        "Ada\tLovelace",
        "Ada\u{0}",
        "Ada\u{7f}",
        "Ada\u{85}Lovelace",
        "Ada\u{2028}Lovelace",
        "Ada\u{2029}Lovelace",
    ] {
        assert_eq!(
            parse(name),
            Err(InvalidSenderName::ControlCharacter),
            "{name:?}"
        );
    }
}

#[test]
fn the_length_limit_counts_characters_not_bytes() {
    let longest = "é".repeat(MAX_SENDER_NAME_CHARS);
    assert_eq!(parse(&longest), Ok(Some(longest.clone())));
    assert_eq!(
        parse(&format!("{longest}é")),
        Err(InvalidSenderName::TooLong)
    );
}

#[test]
fn an_update_keeps_clears_or_sets_the_name() {
    #[derive(serde::Deserialize)]
    struct Patch {
        #[serde(default)]
        name: SenderNameChange,
    }
    let patch = |json: &str| serde_json::from_str::<Patch>(json).map(|patch| patch.name);
    assert_eq!(patch("{}").unwrap(), SenderNameChange::Keep);
    assert_eq!(patch(r#"{"name":null}"#).unwrap(), SenderNameChange::Clear);
    assert_eq!(patch(r#"{"name":"  "}"#).unwrap(), SenderNameChange::Clear);
    assert_eq!(
        patch(r#"{"name":" Ada "}"#).unwrap(),
        SenderNameChange::Set(SenderDisplayName::parse("Ada").unwrap().unwrap())
    );
    assert!(patch(r#"{"name":"Ada\r\nBcc: x@example.com"}"#).is_err());
}
