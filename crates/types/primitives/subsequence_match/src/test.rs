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
