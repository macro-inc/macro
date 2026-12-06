use super::plan::title;
use super::*;

#[test]
fn embedded_images_are_dropped_and_everything_else_kept() {
    let exported = "# Notes\n\nBefore ![logo](data:image/png;base64,AAAA) after.\n\n![][image1]\n\n![chart](https://example.com/chart.png)\n\n[image1]: <data:image/png;base64,iVBORw0KGgo=>\n[link]: https://example.com\n";

    assert_eq!(
        without_embedded_images(exported),
        "# Notes\n\nBefore  after.\n\n\n\n![chart](https://example.com/chart.png)\n\n[link]: https://example.com\n"
    );
}

#[test]
fn a_text_without_images_is_unchanged() {
    let text = "Plain [link](https://example.com) and `![not](an image)` text";

    assert_eq!(without_embedded_images(text), text);
}

#[test]
fn code_and_images_hosted_elsewhere_are_never_touched() {
    let exported = "```\n![x](data:image/png;base64,AAAA)\n[image1]: <data:image/png;base64,AAAA>\n```\n\n![][image2]\n\n[image2]: https://example.com/hosted.png\n\n    ![indented](data:image/png;base64,AAAA)\n";

    assert_eq!(without_embedded_images(exported), exported);
}

#[test]
fn a_data_definition_a_link_uses_is_kept() {
    let exported =
        "[download][attachment]\n\n![][attachment]\n\n[attachment]: <data:text/plain,hello>\n";

    assert_eq!(
        without_embedded_images(exported),
        "[download][attachment]\n\n\n\n[attachment]: <data:text/plain,hello>\n"
    );
}

#[test]
fn an_unused_data_definition_is_left_alone() {
    let exported = "Text.\n\n[unused]: <data:image/png;base64,AAAA>\n";

    assert_eq!(without_embedded_images(exported), exported);
}

#[test]
fn a_long_name_is_cut_to_what_macro_takes_and_kept_whole_as_drive_s() {
    let ascii = "a".repeat(201);
    let (name, source) = title(&ascii, 200);
    assert_eq!(name.len(), 200);
    assert_eq!(source.as_deref(), Some(ascii.as_str()));

    // Each family emoji is one grapheme of several code points.
    let family = "👨‍👩‍👧".repeat(201);
    let (name, source) = title(&family, 200);
    assert_eq!(name.graphemes(true).count(), 200);
    assert_eq!(source.as_deref(), Some(family.as_str()));

    assert_eq!(title("  Plan  ", 200), ("Plan".to_owned(), None));
    assert_eq!(title("   ", 200), ("Untitled".to_owned(), None));
}
