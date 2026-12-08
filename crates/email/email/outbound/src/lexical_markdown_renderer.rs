//! Markdown bodies rendered by the lexical service, the same call the
//! `SendEmail` tool makes for a confirmed send.

use lexical_client::LexicalClient;
use std::time::Duration;

use email_core::{
    markdown_body::{MarkdownBodyRenderer, RenderMarkdownFuture, RenderedMarkdownBody},
    models::EmailErr,
};

/// The lexical service as the email domain's Markdown body renderer.
pub struct LexicalMarkdownRenderer {
    client: LexicalClient,
    timeout: Duration,
}

impl LexicalMarkdownRenderer {
    /// Render through `client`.
    pub fn new(client: LexicalClient) -> Self {
        Self::with_timeout(client, Duration::from_secs(30))
    }

    /// Render through `client` with a deadline covering the request and response body.
    pub fn with_timeout(client: LexicalClient, timeout: Duration) -> Self {
        Self { client, timeout }
    }
}

impl MarkdownBodyRenderer for LexicalMarkdownRenderer {
    fn render<'a>(&'a self, markdown: &'a str) -> RenderMarkdownFuture<'a> {
        Box::pin(async move {
            let rendered =
                tokio::time::timeout(self.timeout, self.client.markdown_to_html(markdown))
                    .await
                    .map_err(|error| EmailErr::BodyRenderFailed(error.into()))?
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
