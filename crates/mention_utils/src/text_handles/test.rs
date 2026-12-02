use super::*;

#[test]
fn finds_handles_written_as_text() {
    assert_eq!(plain_text_handles("@build fix the login"), ["build"]);
    assert_eq!(plain_text_handles("hey @Cursor, look."), ["Cursor"]);
    assert_eq!(
        plain_text_handles("(@build) and @codex: go"),
        ["build", "codex"]
    );
}

#[test]
fn skips_email_addresses_and_domains() {
    assert!(plain_text_handles("mail me@build.test or x@cursor").is_empty());
    assert!(plain_text_handles("see @build.test").is_empty());
}

#[test]
fn skips_code() {
    assert!(plain_text_handles("run `@build` now").is_empty());
    assert!(plain_text_handles("```\n@cursor\n```").is_empty());
    assert_eq!(plain_text_handles("`a` @build `b`"), ["build"]);
}

#[test]
fn skips_mention_chips() {
    let input = r#"<m-user-mention>{"userId":"bot|00000000-0000-0000-0000-00000000c5c5","displayName":"@build"}</m-user-mention> look"#;
    assert!(plain_text_handles(input).is_empty());
    let input = r#"<m-user-mention>{"userId":"macro|a@b.test"}</m-user-mention>@build look"#;
    assert_eq!(plain_text_handles(input), ["build"]);
}
