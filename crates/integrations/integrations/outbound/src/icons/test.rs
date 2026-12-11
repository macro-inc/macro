use super::*;

fn svg(icon: &Icon) -> String {
    let encoded = icon
        .as_str()
        .strip_prefix("data:image/svg+xml;base64,")
        .unwrap();
    String::from_utf8(STANDARD.decode(encoded).unwrap()).unwrap()
}

/// A monogram is an inline SVG icon spelling the name's first letter, the
/// same for the same name.
#[test]
fn a_monogram_is_an_inline_svg_of_the_first_letter() {
    let icon = monogram("linear");

    assert!(svg(&icon).contains(">L</text>"));
    assert_eq!(icon, monogram("linear"));
    assert!(svg(&monogram("  3rd party")).contains(">3</text>"));
    assert!(svg(&monogram("")).contains(">?</text>"));
    assert!(svg(&monogram("<&>")).contains(">?</text>"));
}

/// A vendor URL that is an icon wins; anything else gets the monogram.
#[test]
fn a_vendor_icon_wins_over_the_monogram() {
    assert_eq!(
        vendor_or_monogram(Some("https://logo.example.com/a.png"), "a").as_str(),
        "https://logo.example.com/a.png"
    );
    assert_eq!(
        vendor_or_monogram(Some("http://logo.example.com/a.png"), "a"),
        monogram("a")
    );
    assert_eq!(vendor_or_monogram(None, "a"), monogram("a"));
}
