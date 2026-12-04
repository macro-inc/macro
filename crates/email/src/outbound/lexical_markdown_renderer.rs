//! Markdown bodies rendered by the lexical service, the same call the
//! `SendEmail` tool makes for a confirmed send.

use lexical_client::LexicalClient;

use crate::domain::{
    markdown_body::{MarkdownBodyRenderer, RenderMarkdownFuture, RenderedMarkdownBody},
    models::EmailErr,
};

impl MarkdownBodyRenderer for LexicalClient {
    fn render<'a>(&'a self, markdown: &'a str) -> RenderMarkdownFuture<'a> {
        Box::pin(async move {
            let rendered = self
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
