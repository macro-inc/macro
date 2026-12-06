//! The account pages' askama filters, named for the escaping context so it
//! stays visible in each template: `text` between tags, `attr` inside a
//! double-quoted attribute. They write the bytes `html_escape` always wrote
//! (`&quot;` in attributes, quotes left alone in text), where askama's own
//! escaper would spell them `&#34;` and `&#39;`.

use std::fmt::Display;

use askama::{Values, filters::Safe};

/// Text between tags: `&`, `<` and `>` escaped.
pub(crate) fn text(value: impl Display, _: &dyn Values) -> askama::Result<Safe<String>> {
    Ok(Safe(
        html_escape::encode_text(&value.to_string()).into_owned(),
    ))
}

/// A double-quoted attribute's value: `&`, `<`, `>` and `"` escaped.
pub(crate) fn attr(value: impl Display, _: &dyn Values) -> askama::Result<Safe<String>> {
    Ok(Safe(
        html_escape::encode_double_quoted_attribute(&value.to_string()).into_owned(),
    ))
}

/// A page body from its template. The filters never fail, so neither does
/// rendering; were it to, the page is empty and the log says which.
pub(crate) fn render(template: &impl askama::Template) -> String {
    template.render().unwrap_or_else(|error| {
        tracing::error!(%error, "an account page did not render");
        String::new()
    })
}
