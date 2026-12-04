use super::*;

fn user() -> MacroUserIdStr<'static> {
    MacroUserIdStr::try_from("macro|tester@macro.com".to_string()).expect("valid test user id")
}

#[test]
fn suggested_team_domain_offers_custom_domains_only() {
    // Custom domain: worth suggesting a domain team — the same judgment
    // the teams service applies when claiming a domain on create.
    assert_eq!(suggested_team_domain(&user()).as_deref(), Some("macro.com"));

    // Generic consumer provider: no domain team to suggest.
    let gmail =
        MacroUserIdStr::try_from("macro|tester@gmail.com".to_string()).expect("valid test user id");
    assert_eq!(suggested_team_domain(&gmail), None);
}

#[test]
fn prompt_ids_accept_card_slugs_and_reject_everything_else() {
    for valid in [
        "import:files",
        "home-setup",
        "pull-request-repositories",
        "a1_b",
    ] {
        assert!(PromptId::parse(valid).is_some(), "{valid}");
    }
    for invalid in [
        "",
        "Import:files",
        ":files",
        "has space",
        "slash/id",
        &"a".repeat(65),
    ] {
        assert!(PromptId::parse(invalid).is_none(), "{invalid}");
    }
}
