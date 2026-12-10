use lol_html::html_content::ContentType;
use lol_html::{HtmlRewriter, Settings, element};
use scraper::{Html, Selector};
use std::cell::Cell;

#[cfg(test)]
mod test;

/// Marker class wrapping an injected signature.
const SIGNATURE_CLASS: &str = "macro-email-signature";

/// Pure send-time signature policy, shared by immediate and scheduled delivery.
/// Settings are fetched before entering the persistence transaction; application
/// uses the current locked body so an autosave cannot race body preparation.
#[derive(Debug, Clone, Default)]
pub struct SignaturePreparation {
    pub(crate) settings: Option<crate::ports::LinkEmailSettings>,
    pub(crate) include_signature: Option<bool>,
}

impl SignaturePreparation {
    /// This preparation for an email whose sender was read with the message:
    /// `sender_signature` is that alias's own signature, if it has one.
    pub fn with_sender_signature(&self, sender_signature: Option<String>) -> Self {
        let mut prepared = self.clone();
        if let Some(settings) = &mut prepared.settings {
            settings.sender_signature = sender_signature;
        }
        prepared
    }

    /// Apply the existing per-message override and inbox reply/forward
    /// defaults, with the signature of the email's sender.
    pub fn apply(
        &self,
        is_reply: bool,
        body_html: &mut Option<String>,
        body_text: &mut Option<String>,
    ) {
        if self.include_signature == Some(false) {
            if body_html.as_deref().is_some_and(has_signature)
                && let Some(html) = body_html.take()
            {
                *body_html = Some(strip_signature(&html));
            }
            return;
        }
        if body_html.as_deref().is_some_and(has_signature) {
            return;
        }
        let Some(settings) = &self.settings else {
            return;
        };
        let Some(signature) = settings.signature_for_sender() else {
            return;
        };
        if !self
            .include_signature
            .unwrap_or(!is_reply || settings.signature_on_replies_forwards)
        {
            return;
        }
        if let Some(html) = body_html.take() {
            *body_html = Some(inject_signature(&html, signature));
        }
        let plain = signature_plain_text(signature);
        if !plain.is_empty()
            && let Some(existing) = body_text.take().filter(|s| !s.is_empty())
        {
            *body_text = Some(format!("{existing}\n\n{plain}"));
        }
    }
}

/// Whether the body already carries our signature in its own content (idempotency
/// for re-sends / an old client that still bakes it in). A signature inside a
/// quoted thread (`.macro_quote`) is the replied-to message's and is ignored.
pub(crate) fn has_signature(body_html: &str) -> bool {
    let Ok(sig_sel) = Selector::parse(&format!(".{SIGNATURE_CLASS}")) else {
        return false;
    };
    Html::parse_fragment(body_html).select(&sig_sel).any(|el| {
        !el.ancestors().any(|node| {
            node.value()
                .as_element()
                .and_then(|e| e.attr("class"))
                .is_some_and(|class| class.split_whitespace().any(|c| c == "macro_quote"))
        })
    })
}

/// Injects the (already-sanitized) signature into the outgoing HTML body,
/// wrapped in a `.macro-email-signature` marker div. Placed after the message
/// but above any quoted/forwarded thread (Gmail's ordering): inserted before the
/// first `.macro_quote` block if present, else appended to `<body>`. If neither
/// matches (e.g. a bare fragment with no `<body>`), it is appended to the end so
/// the signature is never silently dropped.
pub(crate) fn inject_signature(body_html: &str, signature_html: &str) -> String {
    // The leading <div><br></div> is a blank line separating the signature from
    // the message body (the text/plain part gets "\n\n" for the same reason).
    // It sits inside the marker div so strip_signature removes it too.
    let wrapped =
        format!(r#"<div class="{SIGNATURE_CLASS}"><div><br></div>{signature_html}</div>"#);

    let has_quote = Selector::parse(".macro_quote")
        .ok()
        .map(|sel| {
            Html::parse_fragment(body_html)
                .select(&sel)
                .next()
                .is_some()
        })
        .unwrap_or(false);

    let done = Cell::new(false);
    let selector = if has_quote { ".macro_quote" } else { "body" };
    let mut output = Vec::new();
    let mut rewriter = HtmlRewriter::new(
        Settings {
            element_content_handlers: vec![element!(selector, |el| {
                if !done.get() {
                    if has_quote {
                        el.before(&wrapped, ContentType::Html);
                    } else {
                        el.append(&wrapped, ContentType::Html);
                    }
                    done.set(true);
                }
                Ok(())
            })],
            ..Settings::default()
        },
        |c: &[u8]| output.extend_from_slice(c),
    );

    if rewriter.write(body_html.as_bytes()).is_err() {
        return format!("{body_html}{wrapped}");
    }
    if rewriter.end().is_err() {
        return format!("{body_html}{wrapped}");
    }
    let mut result = match String::from_utf8(output) {
        Ok(result) => result,
        Err(_) => return format!("{body_html}{wrapped}"),
    };
    // Neither a `<body>` nor a `.macro_quote` matched (e.g. a bare fragment) —
    // append rather than drop the signature.
    if !done.get() {
        result.push_str(&wrapped);
    }
    result
}

/// Removes any server-wrapped signature (the `.macro-email-signature` element
/// and its contents) from the body. Used to honor an explicit
/// `include_signature = false` even when a client already baked one in.
pub(crate) fn strip_signature(body_html: &str) -> String {
    let selector = format!(".{SIGNATURE_CLASS}");
    let mut output = Vec::new();
    let mut rewriter = HtmlRewriter::new(
        Settings {
            element_content_handlers: vec![element!(selector.as_str(), |el| {
                el.remove();
                Ok(())
            })],
            ..Settings::default()
        },
        |c: &[u8]| output.extend_from_slice(c),
    );
    if rewriter.write(body_html.as_bytes()).is_err() {
        return body_html.to_string();
    }
    if rewriter.end().is_err() {
        return body_html.to_string();
    }
    String::from_utf8(output).unwrap_or_else(|_| body_html.to_string())
}

/// Extracts the signature's visible text for the `text/plain` MIME alternative.
/// Uses a block-aware HTML->text conversion so inline tags (`<strong>`, `<a>`, …)
/// stay on one line and only block and table-cell boundaries introduce newlines.
pub(crate) fn signature_plain_text(signature_html: &str) -> String {
    email_utils::body_parsed::html_to_plaintext(signature_html).unwrap_or_default()
}
