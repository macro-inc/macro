use super::*;

const CALL: &str = "<p>Join Macro call: <a href=\"https://macro.example/meet/1\">https://macro.example/meet/1</a></p>";

#[test]
fn plain_text_lines_stay_lines() {
    assert_eq!(
        html_body("Agenda: café ☕ et crème brûlée\r\nZweite Zeile: Grüße\n\nLast"),
        "Agenda: café ☕ et crème brûlée<br>Zweite Zeile: Grüße<br><br>Last"
    );
}

#[test]
fn plain_text_angle_brackets_are_text() {
    assert_eq!(
        html_body("Ask <bob@example.com> about <TBD>\nhttps://example.com/o?x=1&y=é"),
        "Ask &lt;bob@example.com&gt; about &lt;TBD&gt;<br>https://example.com/o?x=1&y=é"
    );
}

#[test]
fn a_bookings_lines_stay_lines_before_its_macro_call_paragraph() {
    let description = format!(
        "Bring the draft\nLink: https://example.com/o?x=1&y=é\n\nManage this booking: https://macro.example/booking/1\n{CALL}"
    );

    assert_eq!(
        html_body(&description),
        format!(
            "Bring the draft<br>Link: https://example.com/o?x=1&y=é<br><br>Manage this booking: https://macro.example/booking/1\n{CALL}"
        )
    );
}

#[test]
fn editor_html_is_unchanged() {
    let description = format!("<p>Bring the budget draft</p>\n{CALL}");

    assert_eq!(html_body(&description), description);
    assert_eq!(
        html_body("<p>One<br>\nTwo</p>\n<ul>\n<li>Three</li>\n</ul>"),
        "<p>One<br>\nTwo</p>\n<ul>\n<li>Three</li>\n</ul>"
    );
}

#[test]
fn a_line_break_between_inline_markup_shows() {
    assert_eq!(
        html_body("<b>Agenda</b>\n<a\nhref=\"https://example.com\">notes</a>\r\nthen"),
        "<b>Agenda</b><br><a\nhref=\"https://example.com\">notes</a><br>then"
    );
}

#[test]
fn outlooks_own_body_is_unchanged() {
    let body = "<html>\r\n<head>\r\n<meta http-equiv=\"Content-Type\" content=\"text/html; charset=utf-8\">\r\n</head>\r\n<body>\r\nLine one<br>\r\nDiese Buchung verwalten: https://macro.example/booking/1\r\n<p>Join Macro call: <a href=\"https://macro.example/meet/1\">\r\nhttps://macro.example/meet/1</a></p>\r\n</body>\r\n</html>\r\n";

    assert!(matches!(html_body(body), Cow::Borrowed(same) if same == body));
}

#[test]
fn a_comment_marks_html() {
    assert_eq!(
        html_body("<!-- note -->Text <TBD>"),
        "<!-- note -->Text <TBD>"
    );
}

#[test]
fn tag_names_ignore_case() {
    assert_eq!(html_body("Line\n<P>Next</P>"), "Line\n<P>Next</P>");
    let document = "<HTML><BODY>One\r\nTwo</BODY></HTML>";
    assert!(matches!(html_body(document), Cow::Borrowed(same) if same == document));
}

#[test]
fn a_bookings_angle_brackets_stay_text_before_its_macro_call_paragraph() {
    let description = format!("Jane <jane@example.com>\nSee <https://example.com/x>\n{CALL}");

    assert_eq!(
        html_body(&description),
        format!("Jane &lt;jane@example.com><br>See &lt;https://example.com/x>\n{CALL}")
    );
}

#[test]
fn a_quoted_bracket_does_not_end_its_tag() {
    assert_eq!(
        html_body("<a title=\"1 > 0\"\nhref=\"https://example.com\">z</a>\nnext"),
        "<a title=\"1 > 0\"\nhref=\"https://example.com\">z</a><br>next"
    );
}

#[test]
fn a_style_keeps_its_source() {
    assert_eq!(
        html_body("<style>\n.a { color: red }\n</style><p class=\"a\">x\ny</p>"),
        "<style>\n.a { color: red }\n</style><p class=\"a\">x<br>y</p>"
    );
}

#[test]
fn googles_html_wrapper_is_html() {
    assert_eq!(
        html_body("<html-blob>Quick sync\nNext</html-blob>"),
        "<html-blob>Quick sync<br>Next</html-blob>"
    );
}

#[test]
fn a_styles_tag_shaped_source_is_not_markup() {
    assert_eq!(
        html_body("<style>.x::before { content: \"<body>\"; }</style>First\nSecond"),
        "<style>.x::before { content: \"<body>\"; }</style>First<br>Second"
    );
    assert_eq!(
        html_body("<STYLE>.x::before { content: \"</style><p>First\nSecond</p>"),
        "<STYLE>.x::before { content: \"</style><p>First<br>Second</p>"
    );
}
