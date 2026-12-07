//! Markdown bodies rendered by the lexical service, the same call the
//! `SendEmail` tool makes for a confirmed send.

use lexical_client::LexicalClient;

use email_core::{
    markdown_body::{MarkdownBodyRenderer, RenderMarkdownFuture, RenderedMarkdownBody},
    models::EmailErr,
};

/// The lexical service as the email domain's Markdown body renderer.
pub struct LexicalMarkdownRenderer(LexicalClient);

impl LexicalMarkdownRenderer {
    /// Render through `client`.
    pub fn new(client: LexicalClient) -> Self {
        Self(client)
    }
}

impl MarkdownBodyRenderer for LexicalMarkdownRenderer {
    fn render<'a>(&'a self, markdown: &'a str) -> RenderMarkdownFuture<'a> {
        Box::pin(async move {
            let rendered = self
                .0
                .markdown_to_html(markdown)
                .await
                .map_err(EmailErr::BodyRenderFailed)?;
            Ok(RenderedMarkdownBody {
                html: rendered.html,
                text: rendered.text,
            })
        })
    }
}

#[cfg(test)]
mod test;
