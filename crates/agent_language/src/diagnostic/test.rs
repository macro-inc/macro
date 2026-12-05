use super::*;

#[test]
fn positions_count_characters_and_every_line_terminator() {
    let src = "ab\ncé\r\nx\u{2028}y\rz";
    let index = LineIndex::new(src);

    assert_eq!(index.position(0), (1, 1));
    assert_eq!(index.position(3), (2, 1));
    // `é` is two bytes: the character after it is column 3.
    assert_eq!(index.position(6), (2, 3));
    assert_eq!(index.position(8), (3, 1));
    assert_eq!(index.position(12), (4, 1));
    assert_eq!(index.position(14), (5, 1));
}

#[test]
fn render_has_five_parts_with_carets_under_the_span() {
    let src = "export async function main({ macro }: CodeContext) {\n  const res = await fetch(url);\n}\n";
    let start = src.find("fetch").unwrap();
    let span = LineIndex::new(src).span(start, start + 5);
    let diagnostic = Diagnostic::new(
        ErrorCode::Name,
        span,
        "`fetch`, which is not declared in this program",
        "nothing is available here",
        Some("use the SDK".to_string()),
    );

    assert_eq!(
        diagnostic.render(src),
        "error[E-NAME] 2:21\n      const res = await fetch(url);\n                        ^^^^^\nfound: `fetch`, which is not declared in this program\nwhy:   nothing is available here\nwrite: use the SDK\n"
    );
}

#[test]
fn every_code_is_listed_once() {
    let mut names: Vec<&str> = ErrorCode::ALL.iter().map(|code| code.as_str()).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), ErrorCode::ALL.len());
    assert!(
        ErrorCode::PARSER
            .iter()
            .all(|code| ErrorCode::ALL.contains(code))
    );
}
