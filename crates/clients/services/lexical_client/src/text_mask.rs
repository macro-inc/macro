//! `/text/mask` and `/text/unmask`: keep what a model must not change out of
//! its reach, then check its output and restore it.
use anyhow::{Context, Result};

use crate::{LexicalClient, parse_markdown::check_response};

/// What the content is; each format has one fixed protection set.
#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum MaskFormat {
    /// Macro Markdown.
    Markdown,
    /// Macro-authored or plain-text email Markdown: also keys `>` quotes and
    /// the `--` signature.
    EmailMarkdown,
    /// A sanitized email body.
    EmailHtml,
}

impl MaskFormat {
    fn as_str(self) -> &'static str {
        match self {
            Self::Markdown => "markdown",
            Self::EmailMarkdown => "email-markdown",
            Self::EmailHtml => "email-html",
        }
    }
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct MaskRequest<'a> {
    format: MaskFormat,
    content: &'a str,
    max_part_chars: usize,
}

#[derive(serde::Deserialize)]
struct MaskResponse {
    parts: Vec<String>,
}

#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct UnmaskRequest<'a> {
    format: MaskFormat,
    content: &'a str,
    parts: &'a [String],
    max_part_chars: usize,
}

/// The restored content, or the parts whose output changed more than text.
#[derive(Debug, PartialEq, serde::Deserialize)]
#[serde(untagged)]
pub enum Unmasked {
    /// Every part passed; keys and attributes are restored.
    Content {
        /// The restored content.
        content: String,
    },
    /// Indexes of the parts that failed the check.
    FailedParts {
        /// Part indexes, ascending.
        #[serde(rename = "failedParts")]
        failed_parts: Vec<usize>,
    },
}

impl LexicalClient {
    /// Splits `content` into parts with everything a model must not change
    /// replaced by `<ZQxxxx/>` keys (and, for email HTML, attributes by `k`).
    #[tracing::instrument(name = "lexical.text_mask", skip_all, err, fields(
        format = format.as_str(),
        characters = content.len(),
        parts = tracing::field::Empty,
    ))]
    pub async fn text_mask(
        &self,
        format: MaskFormat,
        content: &str,
        max_part_chars: usize,
    ) -> Result<Vec<String>> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = check_response(
            self.client
                .post(format!("{}/text/mask", self.url))
                .headers(headers)
                .json(&MaskRequest {
                    format,
                    content,
                    max_part_chars,
                })
                .send()
                .await?,
        )
        .await?;
        let parts = response
            .json::<MaskResponse>()
            .await
            .context("unexpected response")?
            .parts;
        tracing::Span::current().record("parts", parts.len());
        Ok(parts)
    }

    /// Masks `content` again, checks each model output against its part and
    /// restores keys and attributes. `max_part_chars` must match the mask call.
    #[tracing::instrument(name = "lexical.text_unmask", skip_all, err, fields(
        format = format.as_str(),
        parts = parts.len(),
        failed_parts = tracing::field::Empty,
    ))]
    pub async fn text_unmask(
        &self,
        format: MaskFormat,
        content: &str,
        parts: &[String],
        max_part_chars: usize,
    ) -> Result<Unmasked> {
        let mut headers = reqwest::header::HeaderMap::new();
        macro_tower_layers::inject_trace_headers(&mut headers);
        let response = check_response(
            self.client
                .post(format!("{}/text/unmask", self.url))
                .headers(headers)
                .json(&UnmaskRequest {
                    format,
                    content,
                    parts,
                    max_part_chars,
                })
                .send()
                .await?,
        )
        .await?;
        let unmasked: Unmasked = response.json().await.context("unexpected response")?;
        if let Unmasked::FailedParts { failed_parts } = &unmasked {
            tracing::Span::current().record("failed_parts", failed_parts.len());
        }
        Ok(unmasked)
    }
}
