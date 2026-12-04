//! The table of secret shapes, read from `shapes.json`: the one list every
//! masker in the repository uses (this crate, and the TypeScript teammate
//! through a checked copy).

use regex::{Regex, RegexBuilder};
use serde::Deserialize;
use std::sync::LazyLock;
use strum::IntoEnumIterator;

/// The table as JSON, for runtimes that can't link this crate.
pub const SHAPES_JSON: &str = include_str!("../shapes.json");

/// Every kind of secret the table has a shape for.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Hash,
    Deserialize,
    serde::Serialize,
    strum::Display,
    strum::EnumIter,
    strum::IntoStaticStr,
)]
#[serde(rename_all = "camelCase")]
#[strum(serialize_all = "camelCase")]
pub enum SecretKind {
    /// A PEM private key block, to its end line.
    PrivateKey,
    /// The value of an `Authorization`, `Cookie` or API key header.
    CredentialHeader,
    /// The token after `Bearer`.
    Bearer,
    /// The credentials after `Basic`.
    BasicAuth,
    /// A JSON web token.
    Jwt,
    /// A Slack incoming webhook URL's path.
    SlackWebhook,
    /// A Slack bot, user, refresh or config token (`xoxb-`, `xoxp-`, ...).
    SlackToken,
    /// A Slack app-level token (`xapp-`).
    SlackAppToken,
    /// An Anthropic API key.
    AnthropicKey,
    /// An OpenAI project key.
    OpenAiProjectKey,
    /// An OpenAI key.
    OpenAiKey,
    /// A Stripe secret or restricted key.
    StripeKey,
    /// A Stripe webhook signing secret.
    StripeWebhookSecret,
    /// A GitHub classic token (`ghp_`, `gho_`, `ghs_`, `ghu_`, `ghr_`).
    GithubToken,
    /// A GitHub fine-grained personal access token.
    GithubFineGrainedToken,
    /// A GitLab personal access token.
    GitlabToken,
    /// An AWS access key id.
    AwsAccessKey,
    /// A Google API key, Gemini's included.
    GoogleApiKey,
    /// An npm token.
    NpmToken,
    /// A PyPI token.
    PypiToken,
    /// A Hugging Face token.
    HuggingFaceToken,
    /// A URL's userinfo with a password (`postgres://user:password@host`).
    UrlPassword,
    /// The value of a field named as a secret (`DB_PASSWORD=`, `"api_key":`).
    SecretField,
}

/// A check on the masked part, where the shape alone matches ordinary text too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Holds {
    /// Has a digit, or both upper and lower case letters.
    NotProse,
    /// Has upper case, lower case and a digit.
    Mixed,
}

/// What must come right after the masked part, which stays unmasked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum FollowedBy {
    /// The end of the text, or anything but an ASCII letter or digit.
    WordEnd,
    /// An `@`.
    At,
    /// The end of the text, or anything but the ellipsis a mask starts with.
    NotMask,
}

/// How far the masked part of a shape reaches.
#[derive(Debug, Clone, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub(crate) enum SecretPattern {
    /// The text a pattern matches right after the hint.
    Pattern { pattern: String },
    /// Everything up to and with the first match of `until`, or up to the
    /// next `stop_before` or the end of the text when the block was cut.
    #[serde(rename_all = "camelCase")]
    Block { until: String, stop_before: String },
}

/// One shape: a hint that is kept, then the secret that is masked.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Shape {
    pub(crate) kind: SecretKind,
    pub(crate) hint: String,
    pub(crate) secret: SecretPattern,
    #[serde(default)]
    pub(crate) case_insensitive: bool,
    /// May start inside a word: its hint is a word that ends a name
    /// (`DB_PASSWORD=`), not the start of a token.
    #[serde(default)]
    pub(crate) starts_in_word: bool,
    pub(crate) holds: Option<Holds>,
    pub(crate) followed_by: Option<FollowedBy>,
}

/// When a string that matches no shape is masked for looking random.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct RandomRules {
    pub(crate) shortest: usize,
    pub(crate) mixed_entropy: f64,
    pub(crate) most_word_share: f64,
    pub(crate) hex_entropy: f64,
    pub(crate) label_reach: usize,
    pub(crate) secret_label: String,
    pub(crate) url_to_query: String,
}

/// Rules for masking secrets known by value.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct KnownRules {
    pub(crate) shortest: usize,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub(crate) struct Table {
    pub(crate) shapes: Vec<Shape>,
    pub(crate) longest_match: usize,
    pub(crate) data_url: String,
    pub(crate) public_ids: String,
    pub(crate) random: RandomRules,
    pub(crate) known: KnownRules,
}

/// How a shape's secret is found once its hint matched.
pub(crate) enum CompiledSecret {
    /// The hint, anchored at the candidate, then the secret anchored right
    /// after it.
    Pattern { hint: Regex, secret: Regex },
    /// The hint, anchored at the candidate, then the block's end.
    Block {
        hint: Regex,
        until: Regex,
        stop_before: String,
    },
}

pub(crate) struct CompiledShape {
    pub(crate) kind: SecretKind,
    pub(crate) secret: CompiledSecret,
    pub(crate) starts_in_word: bool,
    pub(crate) holds: Option<Holds>,
    pub(crate) followed_by: Option<FollowedBy>,
}

/// The table with its patterns compiled, once.
pub(crate) struct Compiled {
    pub(crate) shapes: Vec<CompiledShape>,
    /// The most UTF-16 units a pattern shape's hint and secret span: each is
    /// matched in a window this long, so a scan stays linear however often a
    /// `holds` check fails.
    pub(crate) longest_match: usize,
    /// Where a shape or a data URL may start: any hint, case-insensitively,
    /// so a candidate is never missed; each is then checked anchored.
    pub(crate) candidates: Regex,
    /// A data URL, anchored: its base64 is an image or a file, never a token.
    pub(crate) data_url: Regex,
    /// A data URL or a URL up to its query, whose path is kept.
    pub(crate) kept_runs: Regex,
    pub(crate) public_ids: Regex,
    pub(crate) secret_label: Regex,
    pub(crate) random: RandomRules,
    pub(crate) known: KnownRules,
}

fn regex(pattern: &str, case_insensitive: bool) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .case_insensitive(case_insensitive)
        .build()
}

pub(crate) fn parse(json: &str) -> Result<Table, serde_json::Error> {
    serde_json::from_str(json)
}

/// Why the table can't be used.
#[derive(Debug, thiserror::Error)]
pub(crate) enum TableError {
    #[error("a pattern doesn't compile")]
    Pattern(#[from] regex::Error),
    #[error("{0} has no shape, or more than one")]
    Kind(SecretKind),
    #[error("{0}'s hint matches nothing, so its scan would not move on")]
    EmptyHint(SecretKind),
}

/// The table compiled, or why it can't be.
pub(crate) fn compile(table: Table) -> Result<Compiled, TableError> {
    for kind in SecretKind::iter() {
        let shapes = table
            .shapes
            .iter()
            .filter(|shape| shape.kind == kind)
            .count();
        if shapes != 1 {
            return Err(TableError::Kind(kind));
        }
    }

    for shape in &table.shapes {
        if regex(&format!("^(?:{})$", shape.hint), shape.case_insensitive)?.is_match("") {
            return Err(TableError::EmptyHint(shape.kind));
        }
    }

    let shapes = table
        .shapes
        .iter()
        .map(|shape| {
            let secret = match &shape.secret {
                SecretPattern::Pattern { pattern } => CompiledSecret::Pattern {
                    hint: regex(&format!("^(?:{})", shape.hint), shape.case_insensitive)?,
                    secret: regex(&format!("^(?:{pattern})"), shape.case_insensitive)?,
                },
                SecretPattern::Block { until, stop_before } => CompiledSecret::Block {
                    hint: regex(&format!("^(?:{})", shape.hint), shape.case_insensitive)?,
                    until: regex(until, false)?,
                    stop_before: stop_before.clone(),
                },
            };
            Ok(CompiledShape {
                kind: shape.kind,
                secret,
                starts_in_word: shape.starts_in_word,
                holds: shape.holds,
                followed_by: shape.followed_by,
            })
        })
        .collect::<Result<Vec<_>, TableError>>()?;

    let hints = std::iter::once(table.data_url.as_str())
        .chain(table.shapes.iter().map(|shape| shape.hint.as_str()))
        .map(|hint| format!("(?:{hint})"))
        .collect::<Vec<_>>()
        .join("|");

    Ok(Compiled {
        shapes,
        longest_match: table.longest_match,
        candidates: regex(&hints, true)?,
        data_url: regex(&format!("^(?:{})", table.data_url), false)?,
        kept_runs: regex(
            &format!("{}|{}", table.data_url, table.random.url_to_query),
            false,
        )?,
        public_ids: regex(&table.public_ids, false)?,
        secret_label: regex(&table.random.secret_label, true)?,
        random: table.random,
        known: table.known,
    })
}

/// The compiled table. `shapes.json` is compiled into the crate and its
/// tests compile it, so this can't fail in a build whose tests passed: the
/// one place the crate may panic (CS-57), on constant data.
pub(crate) static TABLE: LazyLock<Compiled> = LazyLock::new(|| {
    let table = parse(SHAPES_JSON).expect("shapes.json is checked by the crate's tests");
    compile(table).expect("shapes.json's patterns are checked by the crate's tests")
});
