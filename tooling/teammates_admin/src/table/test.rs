use super::*;

#[test]
fn columns_line_up_under_their_headers() {
    let rendered = render(
        &["NAME", "STATUS"],
        &[
            vec!["fc-host-1".to_owned(), "admitting".to_owned()],
            vec!["a".to_owned(), "-".to_owned()],
        ],
    );

    assert_eq!(
        rendered,
        "NAME       STATUS\nfc-host-1  admitting\na          -"
    );
}
