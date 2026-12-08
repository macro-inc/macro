//! Email bodies written as Markdown. The rendering service stays behind a port.

use std::{future::Future, pin::Pin};

use super::models::EmailErr;

/// A Markdown body rendered into the two parts a MIME message carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderedMarkdownBody {
    /// The HTML part, exported the way the draft composer exports it.
    pub html: String,
    /// The plain-text alternative.
    pub text: String,
}

/// Render result, boxed so a service can inject the capability without
/// propagating transport-specific generics to every email consumer.
pub type RenderMarkdownFuture<'a> =
    Pin<Box<dyn Future<Output = Result<RenderedMarkdownBody, EmailErr>> + Send + 'a>>;

/// Renders a Markdown email body the way a confirmed send renders its body.
pub trait MarkdownBodyRenderer: Send + Sync + 'static {
    /// Render `markdown` into HTML and plain text.
    fn render<'a>(&'a self, markdown: &'a str) -> RenderMarkdownFuture<'a>;
}

/// Hosts that never receive Markdown bodies refuse them.
pub struct UnavailableMarkdownBodyRenderer;

impl MarkdownBodyRenderer for UnavailableMarkdownBodyRenderer {
    fn render<'a>(&'a self, _markdown: &'a str) -> RenderMarkdownFuture<'a> {
        Box::pin(async { Err(EmailErr::MarkdownBodyUnavailable) })
    }
}
