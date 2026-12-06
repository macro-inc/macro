//! What tests of pages that use the site's layout read back.

/// Where a submitted connect form's answer navigates on to: the URL in its
/// `<meta http-equiv="refresh">`, unescaped, or `None` for any other page.
pub fn onward_url(html: &str) -> Option<String> {
    let start = html.find(r#"<meta http-equiv="refresh" content="0;url="#)?;
    let rest = &html[start + r#"<meta http-equiv="refresh" content="0;url="#.len()..];
    let url = &rest[..rest.find('"')?];
    Some(html_escape::decode_html_entities(url).into_owned())
}
