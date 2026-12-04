use super::*;

#[test]
fn truncate_preserving_tags_no_tags() {
    let result = truncate_preserving_tags("hello world", 5);
    assert_eq!(result, "hello...");
}

#[test]
fn truncate_preserving_tags_within_limit() {
    let result = truncate_preserving_tags("hello", 10);
    assert_eq!(result, "hello");
}

#[test]
fn truncate_preserving_tags_with_highlight() {
    let result = truncate_preserving_tags("say <macro_em>hello</macro_em> world", 20);
    assert_eq!(result, "say <macro_em>hello</macro_em> world");
}

#[test]
fn truncate_preserving_tags_cuts_after_highlight() {
    let result = truncate_preserving_tags("say <macro_em>hello</macro_em> world foo bar", 12);
    assert_eq!(result, "say <macro_em>hello</macro_em> wo...");
}

#[test]
fn truncate_preserving_tags_closes_open_tag() {
    let result = truncate_preserving_tags("<macro_em>hello world</macro_em>", 7);
    assert_eq!(result, "<macro_em>hello w</macro_em>...");
}

#[test]
fn truncate_preserving_tags_excludes_tags_from_count() {
    let input = "a<macro_em>b</macro_em>c";
    let result = truncate_preserving_tags(input, 3);
    assert_eq!(result, "a<macro_em>b</macro_em>c");
}

#[test]
fn window_highlight_near_start() {
    let input = "say <macro_em>hello</macro_em> world";
    let result = window_around_highlight(input, 300);
    assert_eq!(result, "say <macro_em>hello</macro_em> world");
}

#[test]
fn window_highlight_far_from_start() {
    let padding = "x".repeat(300);
    let input = format!("{padding} say <macro_em>hello</macro_em> world end");
    let result = window_around_highlight(&input, 1000);
    assert!(result.starts_with("..."));
    assert!(result.contains("<macro_em>hello</macro_em>"));
    let before_tag = result.find("<macro_em>").unwrap();
    let visible_before: usize = result[..before_tag]
        .replace(OPEN_TAG, "")
        .replace(CLOSE_TAG, "")
        .chars()
        .count();
    assert!(
        visible_before <= CHARS_BEFORE_HIGHLIGHT + 10,
        "expected <= {} chars before highlight, got {}",
        CHARS_BEFORE_HIGHLIGHT + 10,
        visible_before
    );
}

#[test]
fn window_no_highlight_tag() {
    let input = "just some text without any highlight tags at all";
    let result = window_around_highlight(input, 20);
    assert_eq!(result, "just some text witho...");
}

#[test]
fn window_trims_on_word_boundary() {
    let padding = "word ".repeat(100);
    let input = format!("{padding}<macro_em>match</macro_em> end");
    let result = window_around_highlight(&input, 1000);
    assert!(result.starts_with("..."));
    let after_ellipsis = &result[3..];
    assert!(
        !after_ellipsis.starts_with(' '),
        "should trim to word boundary, got: {after_ellipsis}"
    );
}

#[test]
fn normalize_strips_invisible_and_collapses_whitespace() {
    let input = "hello\n\n  world\u{200B}foo";
    let result = normalize_highlight_fragment(input);
    assert_eq!(result, "hello worldfoo");
}

#[test]
fn normalize_preserves_highlight_tags() {
    let input = "say <macro_em>hello</macro_em> world";
    let result = normalize_highlight_fragment(input);
    assert_eq!(result, "say <macro_em>hello</macro_em> world");
}

#[test]
fn normalize_windows_when_highlight_is_far() {
    let padding = "a ".repeat(200);
    let input = format!("{padding}<macro_em>match</macro_em> end");
    let result = normalize_highlight_fragment(&input);
    assert!(result.contains("<macro_em>match</macro_em>"));
    assert!(result.starts_with("..."));
}

#[test]
fn find_tag_aware_byte_offset_skips_tags() {
    let s = "ab<macro_em>cd</macro_em>ef";
    let offset = find_tag_aware_byte_offset(s, 4);
    let remaining = &s[offset..];
    assert_eq!(remaining.replace(OPEN_TAG, "").replace(CLOSE_TAG, ""), "ef");
}

#[test]
fn find_tag_aware_byte_offset_handles_no_tags() {
    let s = "abcdef";
    let offset = find_tag_aware_byte_offset(s, 3);
    assert_eq!(&s[offset..], "def");
}

#[test]
fn find_tag_aware_byte_offset_handles_utf8() {
    let s = "café";
    let offset = find_tag_aware_byte_offset(s, "caf".len());
    assert_eq!(&s[offset..], "é");
}

#[test]
fn merge_highlights_across_at_joins_email_tokens() {
    let input = "sent to <macro_em>hutch</macro_em>@<macro_em>macro.com</macro_em> today";
    let result = merge_highlights_across_at(input);
    assert_eq!(result, "sent to <macro_em>hutch@macro.com</macro_em> today");
}

#[test]
fn merge_highlights_across_at_leaves_standalone_highlights() {
    let input = "say <macro_em>hello</macro_em> world";
    let result = merge_highlights_across_at(input);
    assert_eq!(result, "say <macro_em>hello</macro_em> world");
}

#[test]
fn merge_highlights_across_at_leaves_plain_at_symbol() {
    let input = "contact us @ <macro_em>macro</macro_em>";
    let result = merge_highlights_across_at(input);
    assert_eq!(result, "contact us @ <macro_em>macro</macro_em>");
}

#[test]
fn merge_highlights_across_at_multiple_pairs() {
    let input = "<macro_em>a</macro_em>@<macro_em>b.com</macro_em> and <macro_em>c</macro_em>@<macro_em>d.org</macro_em>";
    let result = merge_highlights_across_at(input);
    assert_eq!(
        result,
        "<macro_em>a@b.com</macro_em> and <macro_em>c@d.org</macro_em>"
    );
}

#[test]
fn normalize_merges_email_highlight_tokens() {
    let input = "hi <macro_em>hutch</macro_em>@<macro_em>macro.com</macro_em> thanks";
    let result = normalize_highlight_fragment(input);
    assert_eq!(result, "hi <macro_em>hutch@macro.com</macro_em> thanks");
}

#[test]
fn window_real_world_email_fragment() {
    let input = "Hi Gabriel, We often need to copy email to other tools — our notes, todo list, or Slack. In Gmail and Outlook, this is error prone and tedious. In Superhuman Mail, it is accurate and instantaneous: Hit Cmd+C (Mac) or Ctrl+C (Windows) to copy the current message. Hit it again to copy the conversation. Hit Cmd+V (Mac) or Ctrl+V (Windows) to paste wherever you want. You can even paste straight into Superhuman Mail! No selecting, no dragging, no fuss. I'd love to hear what you think: please reply and say <macro_em>hello</macro_em> :) Speak soon, Rahul";
    let result = window_around_highlight(input, MAX_VISIBLE_FRAGMENT_CHARS);
    assert!(result.contains("<macro_em>hello</macro_em>"));
    let tag_pos = result.find("<macro_em>").unwrap();
    let visible_before: usize = result[..tag_pos]
        .replace(OPEN_TAG, "")
        .replace(CLOSE_TAG, "")
        .chars()
        .count();
    assert!(
        visible_before <= CHARS_BEFORE_HIGHLIGHT + 10,
        "highlight should be within first ~{} chars, but was at {}",
        CHARS_BEFORE_HIGHLIGHT,
        visible_before
    );
}

/// A message found only through a link it shares shows that link as its
/// snippet; one whose text matched keeps its text.
#[test]
fn a_link_stands_in_for_text_that_did_not_match() {
    let keys = || Keys {
        title_key: "name",
        content_key: "content",
    };
    let link = "https://app.<macro_em>sketchpad</macro_em>.example/file/0ABC".to_string();
    let text = "the <macro_em>sketchpad</macro_em> designs".to_string();

    let link_only = parse_highlight_hit(
        HashMap::from([("links".to_string(), vec![link.clone()])]),
        keys(),
    );
    assert_eq!(link_only.content, std::slice::from_ref(&link));

    // The index holds `_` in a link as U+FF3F; the snippet shows it as written.
    let underscored = parse_highlight_hit(
        HashMap::from([(
            "links".to_string(),
            vec![
                "https://en.wikipedia.org/wiki/Solar\u{FF3F}<macro_em>System</macro_em>"
                    .to_string(),
            ],
        )]),
        keys(),
    );
    assert_eq!(
        underscored.content,
        ["https://en.wikipedia.org/wiki/Solar_<macro_em>System</macro_em>"]
    );

    let both = parse_highlight_hit(
        HashMap::from([
            ("content".to_string(), vec![text.clone()]),
            ("links".to_string(), vec![link]),
        ]),
        keys(),
    );
    assert_eq!(both.content, [text]);
}
