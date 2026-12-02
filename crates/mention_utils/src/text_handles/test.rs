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
fn skips_urls_and_package_scopes() {
    assert!(plain_text_handles("see https://video.test/@cursor").is_empty());
    assert!(plain_text_handles("[post](https://blog.test/@build/x)").is_empty());
    assert!(plain_text_handles("npm i @cursor/sdk").is_empty());
}

#[test]
fn reads_text_with_a_stray_angle_bracket() {
    assert_eq!(
        plain_text_handles("@build fix the `Option<T>` handling"),
        ["build"]
    );
    assert_eq!(plain_text_handles("@cursor the <div> is off"), ["cursor"]);
}

#[test]
fn skips_quoted_lines() {
    assert!(plain_text_handles("> @build fix it\nagreed").is_empty());
    assert_eq!(plain_text_handles("> earlier\n@build go"), ["build"]);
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

#[test]
fn skips_tilde_fences_and_reads_past_an_unpaired_backtick() {
    assert!(plain_text_handles("~~~\n@build\n~~~").is_empty());
    assert_eq!(plain_text_handles("~~~\ncode\n~~~\n@build go"), ["build"]);
    assert_eq!(plain_text_handles("it's ` broken @build fix"), ["build"]);
    assert_eq!(plain_text_handles("```@cursor```\n@build go"), ["build"]);
}

#[test]
fn never_reads_a_broken_chips_json_as_typed() {
    // The JSON doesn't parse, so the chip stays in the text raw.
    let input = r#"<m-user-mention>{"userId":"bot|00000000-0000-0000-0000-00000000c5c5","displayName":"@build",}</m-user-mention> look"#;
    assert!(plain_text_handles(input).is_empty());
    let unclosed = r#"hi <m-user-mention>{"displayName": "@build""#;
    assert!(plain_text_handles(unclosed).is_empty());
}
