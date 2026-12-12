use super::*;

#[test]
fn preserves_unicode_normalization_and_literal_subsequence_matching() {
    assert_eq!(normalize_text("  CAFÉ\tİ\n计划  "), "café i\u{307} 计划");
    assert_eq!(subsequence_score("aéxb", "ab"), Some(0.5));
    assert_eq!(subsequence_score("weekly plan", "plan"), Some(1.0));
    assert_eq!(subsequence_score("weekly plan", "lan"), Some(0.9));
    assert!(subsequence_score("100%_\\", "%_\\").is_some());
    assert_eq!(subsequence_score("100 plain", "%"), None);
    assert_eq!(subsequence_score("a\0b", "a\0b"), Some(1.0));
    assert_eq!(subsequence_score("abc", "acb"), None);
}

#[test]
fn run_scoring_accepts_whole_words_and_runs_across_words_only() {
    assert_eq!(run_score("weekly plan", "plan"), Some(1.0));
    assert_eq!(run_score("weekly plan", "lan"), Some(0.9));
    assert_eq!(run_score("user zero", "userzero"), Some(1.0));
    assert_eq!(run_score("macro support x campus events", "acme"), None);
    assert_eq!(run_score("a\0b", "a\0b"), Some(1.0));
}

/// Shared with the browser's `holdsTokenRun` (apps/web `string.test.ts`).
#[test]
fn both_matches_agree_with_the_shared_fixtures() {
    for line in include_str!("run-fixtures.tsv").lines().skip(1) {
        let [text, token, holds, subsequence] = line.split('\t').collect::<Vec<_>>()[..] else {
            panic!("bad fixture line {line:?}");
        };
        let text = &text.replace("{tld}", &TOP_LEVEL_MARK.to_string());
        assert_eq!(holds_run(text, token), holds == "1", "{text:?} {token:?}");
        assert_eq!(
            run_score(text, token).is_some(),
            holds == "1",
            "{text:?} {token:?}"
        );
        assert_eq!(
            subsequence_score(text, token).is_some(),
            subsequence == "1",
            "{text:?} {token:?}"
        );
    }
}

#[test]
fn a_domain_is_marked_before_its_last_label() {
    assert_eq!(
        mark_top_level_label("acme.com"),
        format!("acme.{TOP_LEVEL_MARK}com")
    );
    assert_eq!(
        mark_top_level_label("mail.acme.co.uk"),
        format!("mail.acme.co.{TOP_LEVEL_MARK}uk")
    );
    assert_eq!(mark_top_level_label("localhost"), "localhost");
}

#[test]
fn a_run_never_starts_in_a_marked_last_label() {
    let text = format!("ana | acme.{TOP_LEVEL_MARK}com");
    assert_eq!(run_score(&text, "acme"), Some(1.0));
    assert_eq!(run_score(&text, "acme.com"), Some(1.0));
    assert_eq!(run_score(&text, "me.com"), Some(0.9));
    assert_eq!(run_score(&text, "com"), None);
    assert_eq!(run_score(&text, "m"), Some(0.9));
}
