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
