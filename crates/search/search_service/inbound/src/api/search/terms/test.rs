use std::sync::atomic::{AtomicUsize, Ordering};

use super::*;
use macro_user_id::user_id::MacroUserIdStr;
use search_cursor_types::CursorTermMatching;
use search_service_core::term_matching::{
    TermMatchingRollout, resolve_document_term_matching, term_matching_for_cursor,
};

#[test]
fn test_split_search_terms_simple() {
    assert_eq!(
        split_search_terms(&["hello world".to_string()]),
        vec!["hello", "world"]
    );
}

#[test]
fn test_split_search_terms_multiple_spaces() {
    assert_eq!(
        split_search_terms(&["hello   world".to_string()]),
        vec!["hello", "world"]
    );
}

#[test]
fn test_split_search_terms_single_word() {
    assert_eq!(split_search_terms(&["hello".to_string()]), vec!["hello"]);
}

#[test]
fn test_split_search_terms_strips_quotes() {
    assert_eq!(
        split_search_terms(&[r#""hello""#.to_string()]),
        vec!["hello"]
    );
}

#[test]
fn test_split_search_terms_quoted_phrases() {
    assert_eq!(
        split_search_terms(&[r#""hello world" test "foo bar""#.to_string()]),
        vec!["hello world", "test", "foo bar"]
    );
}

#[test]
fn test_split_search_terms_quoted_mixed_with_unquoted() {
    assert_eq!(
        split_search_terms(&[r#"foo "bar" baz"#.to_string()]),
        vec!["foo", "bar", "baz"]
    );
}

#[test]
fn a_term_typed_in_quotes_stays_quoted_for_the_operator_readers() {
    for (typed, read) in [
        (
            r#"cloudflare "OR" webhook"#,
            vec!["cloudflare", r#""OR""#, "webhook"],
        ),
        (
            "cloudflare “or” webhook",
            vec!["cloudflare", r#""or""#, "webhook"],
        ),
        ("tea OR coffee", vec!["tea", "OR", "coffee"]),
        (r#""tea or coffee""#, vec![r#""tea or coffee""#]),
        (r#""orange""#, vec![r#""orange""#]),
        (r#"launch "from:me""#, vec!["launch", r#""from:me""#]),
        ("launch “from:me”", vec!["launch", r#""from:me""#]),
        (r#""type:doc" launch"#, vec![r#""type:doc""#, "launch"]),
        (r#"launch "-plan""#, vec!["launch", r#""-plan""#]),
        (r#""from:me"#, vec![r#""from:me""#]),
        (r#"from:"Ana Lima""#, vec!["from:Ana Lima"]),
        (r#"-"team lunch""#, vec!["-team lunch"]),
    ] {
        assert_eq!(split_operator_terms(&[typed.to_string()]), read, "{typed}");
    }
    assert_eq!(
        split_search_terms(&[r#"cloudflare "OR" webhook"#.to_string()]),
        ["cloudflare", "OR", "webhook"],
        "every other reader of the terms gets the word without its quotes"
    );
}

#[test]
fn a_quoted_term_is_searched_without_its_quotes() {
    assert_eq!(as_searched(r#""OR""#.to_string()), "OR");
    assert_eq!(as_searched(r#""or""#.to_string()), "or");
    assert_eq!(as_searched("OR".to_string()), "OR");
    assert_eq!(as_searched(r#""from:me""#.to_string()), "from:me");
    assert_eq!(as_searched(r#""-plan""#.to_string()), "-plan");
    assert_eq!(
        as_searched(r#""tea or coffee""#.to_string()),
        "tea or coffee"
    );
    assert_eq!(as_searched("from:me".to_string()), "from:me");
}

#[test]
fn channel_names_drop_only_the_or_that_joins() {
    for (typed, name) in [
        ("postgres or mysql", "postgres mysql"),
        ("postgres OR mysql", "postgres mysql"),
        (r#"postgres "or" mysql"#, "postgres or mysql"),
        (r#""postgres or mysql""#, "postgres or mysql"),
        ("or", "or"),
        ("OR -", "OR -"),
        ("launch", "launch"),
    ] {
        assert_eq!(
            channel_name_search_term(&typed_terms(&[typed.to_string()])),
            name,
            "{typed}"
        );
    }
}

#[test]
fn curly_quotes_split_as_straight_quotes_do() {
    for (curly, straight) in [
        ("“team lunch”", r#""team lunch""#),
        (
            "“team lunch” menu “next week”",
            r#""team lunch" menu "next week""#,
        ),
        ("subject:“team lunch”", r#"subject:"team lunch""#),
        ("-“team lunch”", r#"-"team lunch""#),
        ("„team lunch“", r#""team lunch""#),
        ("“team lunch\"", r#""team lunch""#),
        ("“team lunch", r#""team lunch"#),
        ("“lunch”", r#""lunch""#),
        ("bo’s ‘lunch’", "bo’s ‘lunch’"),
    ] {
        assert_eq!(
            split_search_terms(&[curly.to_string()]),
            split_search_terms(&[straight.to_string()]),
            "{curly}"
        );
    }
    assert_eq!(
        split_search_terms(&["subject:“team lunch” menu".to_string()]),
        vec!["subject:team lunch", "menu"]
    );
}

#[test]
fn test_split_search_terms_empty_string() {
    let result: Vec<String> = split_search_terms(&["".to_string()]);
    assert!(result.is_empty());
}

#[test]
fn test_split_search_terms_leading_trailing_whitespace() {
    assert_eq!(
        split_search_terms(&["  hello world  ".to_string()]),
        vec!["hello", "world"]
    );
}

fn terms(input: &[&str]) -> Vec<String> {
    input.iter().map(|term| term.to_string()).collect()
}

#[test]
fn drop_wordless_terms_removes_bare_punctuation_from_word_queries() {
    for match_type in [MatchType::Partial, MatchType::Exact] {
        assert_eq!(
            drop_wordless_terms(terms(&["OOO", "-", "therapy"]), match_type),
            vec!["OOO", "therapy"]
        );
        assert_eq!(
            drop_wordless_terms(terms(&["ux", "invite", "@", "Sat", "&", "|"]), match_type),
            vec!["ux", "invite", "Sat"]
        );
    }
}

#[test]
fn drop_wordless_terms_keeps_punctuation_inside_words() {
    let input = terms(&[
        "[jackson]",
        "(Orillia)",
        "fold-in",
        "@gab",
        "11:30am",
        "café",
        "日本",
    ]);
    assert_eq!(
        drop_wordless_terms(input.clone(), MatchType::Partial),
        input
    );
}

#[test]
fn drop_wordless_terms_keeps_regexp_and_query_syntax() {
    for match_type in [MatchType::Regexp, MatchType::Query] {
        let input = terms(&["foo", ".*", "-"]);
        assert_eq!(drop_wordless_terms(input.clone(), match_type), input);
    }
}

#[test]
fn drop_wordless_terms_leaves_a_query_of_only_punctuation_unchanged() {
    let input = terms(&["---", "@"]);
    assert_eq!(
        drop_wordless_terms(input.clone(), MatchType::Partial),
        input
    );
}

struct Rollout {
    enabled: bool,
    reads: AtomicUsize,
}

impl Rollout {
    fn new(enabled: bool) -> Self {
        Self {
            enabled,
            reads: AtomicUsize::new(0),
        }
    }
}

#[async_trait::async_trait]
impl TermMatchingRollout for Rollout {
    async fn dynamic_enabled_for(&self, _caller: MacroUserIdStr<'_>) -> bool {
        self.reads.fetch_add(1, Ordering::SeqCst);
        self.enabled
    }
}

const CALLER: &str = "macro|person@example.com";

#[tokio::test]
async fn a_request_that_does_not_ask_stays_strict_without_reading_the_rollout() {
    let rollout = Rollout::new(true);

    let matching =
        resolve_document_term_matching(&rollout, CALLER, DocumentTermMatching::All, 7, None).await;

    assert_eq!(matching, DocumentTermMatching::All);
    assert_eq!(rollout.reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_dynamic_request_is_strict_while_the_rollout_is_off() {
    let rollout = Rollout::new(false);

    let matching =
        resolve_document_term_matching(&rollout, CALLER, DocumentTermMatching::Dynamic, 7, None)
            .await;

    assert_eq!(matching, DocumentTermMatching::All);
    assert_eq!(rollout.reads.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_dynamic_request_is_dynamic_once_the_rollout_is_on() {
    let rollout = Rollout::new(true);

    let matching =
        resolve_document_term_matching(&rollout, CALLER, DocumentTermMatching::Dynamic, 3, None)
            .await;

    assert_eq!(matching, DocumentTermMatching::Dynamic);
}

#[tokio::test]
async fn a_short_query_stays_strict_without_reading_the_rollout() {
    let rollout = Rollout::new(true);

    let matching =
        resolve_document_term_matching(&rollout, CALLER, DocumentTermMatching::Dynamic, 2, None)
            .await;

    assert_eq!(matching, DocumentTermMatching::All);
    assert_eq!(rollout.reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_later_page_runs_its_first_pages_mode_without_reading_the_rollout() {
    // The first page ran strict in a process that had not learned the flag;
    // this process has it on.
    let rollout = Rollout::new(true);
    let matching = resolve_document_term_matching(
        &rollout,
        CALLER,
        DocumentTermMatching::Dynamic,
        7,
        Some(CursorTermMatching::All),
    )
    .await;
    assert_eq!(matching, DocumentTermMatching::All);
    assert_eq!(rollout.reads.load(Ordering::SeqCst), 0);

    // The first page ran dynamic; this process has not learned the flag.
    let rollout = Rollout::new(false);
    let matching = resolve_document_term_matching(
        &rollout,
        CALLER,
        DocumentTermMatching::Dynamic,
        7,
        Some(CursorTermMatching::Dynamic),
    )
    .await;
    assert_eq!(matching, DocumentTermMatching::Dynamic);
    assert_eq!(rollout.reads.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_cursor_cannot_turn_dynamic_matching_on_for_a_request_that_did_not_ask() {
    let rollout = Rollout::new(true);

    let matching = resolve_document_term_matching(
        &rollout,
        CALLER,
        DocumentTermMatching::All,
        7,
        Some(CursorTermMatching::Dynamic),
    )
    .await;

    assert_eq!(matching, DocumentTermMatching::All);
}

#[tokio::test]
async fn a_cursor_from_before_the_mode_was_carried_decides_per_page() {
    let legacy = r#"{"chat_name_cursor":"Done","content_cursor":{"NotDone":null},"project_name_cursor":"Done","crm_company_cursor":"Done","channel_name_cursor":"Done"}"#;
    let cursor: search_cursor_types::SearchCursor =
        serde_json::from_str(legacy).expect("legacy cursor decodes");
    let rollout = Rollout::new(true);

    let matching = resolve_document_term_matching(
        &rollout,
        CALLER,
        DocumentTermMatching::Dynamic,
        7,
        cursor.document_term_matching,
    )
    .await;

    assert_eq!(matching, DocumentTermMatching::Dynamic);
    assert_eq!(rollout.reads.load(Ordering::SeqCst), 1);
}

#[tokio::test]
async fn a_cursor_does_not_make_a_short_query_dynamic() {
    let rollout = Rollout::new(true);

    let matching = resolve_document_term_matching(
        &rollout,
        CALLER,
        DocumentTermMatching::Dynamic,
        2,
        Some(CursorTermMatching::Dynamic),
    )
    .await;

    assert_eq!(matching, DocumentTermMatching::All);
}

#[test]
fn the_next_cursor_carries_the_mode_only_where_dynamic_matching_could_apply() {
    assert_eq!(
        term_matching_for_cursor(
            DocumentTermMatching::Dynamic,
            3,
            DocumentTermMatching::Dynamic
        ),
        Some(CursorTermMatching::Dynamic)
    );
    assert_eq!(
        term_matching_for_cursor(DocumentTermMatching::Dynamic, 3, DocumentTermMatching::All),
        Some(CursorTermMatching::All)
    );
    assert_eq!(
        term_matching_for_cursor(DocumentTermMatching::All, 3, DocumentTermMatching::All),
        None
    );
    assert_eq!(
        term_matching_for_cursor(DocumentTermMatching::Dynamic, 2, DocumentTermMatching::All),
        None
    );
}

#[test]
fn a_request_asks_for_the_document_term_matching_it_names() {
    assert_eq!(
        requested_document_term_matching(TermMatching::All),
        DocumentTermMatching::All
    );
    assert_eq!(
        requested_document_term_matching(TermMatching::Dynamic),
        DocumentTermMatching::Dynamic
    );
}

#[test]
fn a_request_without_the_field_asks_for_strict_matching() -> Result<(), serde_json::Error> {
    // The SDK and AI tools send no `term_matching`.
    let request: search_types::unified::UnifiedSearchRequest =
        serde_json::from_value(serde_json::json!({
            "query": "quarterly revenue forecast",
            "match_type": "partial",
        }))?;

    assert_eq!(request.term_matching, TermMatching::All);
    Ok(())
}

#[test]
fn trimmed_query_accepts_one_and_two_character_queries() {
    assert_eq!(trimmed_query("a").ok(), Some("a"));
    assert_eq!(trimmed_query(" pr ").ok(), Some("pr"));
    assert_eq!(trimmed_query("项").ok(), Some("项"));
}

#[test]
fn trimmed_query_rejects_a_blank_query() {
    assert!(matches!(trimmed_query(""), Err(SearchError::EmptyQuery)));
    assert!(matches!(
        trimmed_query(" \t "),
        Err(SearchError::EmptyQuery)
    ));
}

#[test]
fn trimmed_query_rejects_quotes_around_nothing() {
    assert!(matches!(trimmed_query("\""), Err(SearchError::EmptyQuery)));
    assert!(matches!(
        trimmed_query("\" \""),
        Err(SearchError::EmptyQuery)
    ));
    assert!(matches!(trimmed_query("“ ”"), Err(SearchError::EmptyQuery)));
    assert_eq!(trimmed_query("\"a\"").ok(), Some("\"a\""));
    assert_eq!(trimmed_query("“a”").ok(), Some("“a”"));
}

#[test]
fn one_leading_minus_before_a_word_leaves_it_out() {
    assert_eq!(left_out("-draft"), Some("draft"));
    assert_eq!(left_out("-team lunch"), Some("team lunch"));
    assert_eq!(left_out("-q3"), Some("q3"));
    assert_eq!(left_out("e-mail"), None);
    assert_eq!(left_out("--force"), None);
    assert_eq!(left_out("-"), None);
    assert_eq!(left_out("-—"), None);
    assert_eq!(left_out("draft"), None);
}

#[test]
fn left_out_terms_are_taken_only_from_plain_word_searches() {
    let terms = || {
        vec![
            "budget".to_string(),
            "-draft".to_string(),
            "e-mail".to_string(),
        ]
    };

    let (kept, left_out) = take_left_out_terms(terms(), MatchType::Partial);
    assert_eq!(kept, ["budget", "e-mail"]);
    assert_eq!(left_out, ["draft"]);

    let (kept, left_out) = take_left_out_terms(terms(), MatchType::Exact);
    assert_eq!(kept, ["budget", "e-mail"]);
    assert_eq!(left_out, ["draft"]);

    let (kept, left_out) = take_left_out_terms(terms(), MatchType::Regexp);
    assert_eq!(kept, ["budget", "-draft", "e-mail"]);
    assert!(left_out.is_empty());
}
