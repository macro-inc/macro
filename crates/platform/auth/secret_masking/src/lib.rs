//! Secrets masked out of text: the one masker for the whole repository.
//!
//! [`mask`] finds known token shapes (`shapes.json`: Slack, GitHub, AWS,
//! OpenAI, Anthropic and Google keys, JWTs, bearer and basic credentials,
//! credential headers, secret fields, private keys, ...), keeps a short hint
//! of each and masks the rest (`xoxb-…[redacted 44 chars]`), then masks any
//! other long, random-looking string whole (`…[redacted 24 chars]`). A
//! [`Masker`] also masks secrets known by value (`…[redacted SLACK_TOKEN]`).
//!
//! UUIDs, hashes and other hex ids (unless a secret's label is shortly before
//! them on their line), words and identifiers, a URL up to its query, a data
//! URL's base64, and Stripe's public ids stay, so masked text stays readable.
//! A token of a shape the table doesn't know that is all one case, in a URL's
//! path, or shorter than the table's `random.shortest`, gets through.
//!
//! Masking is idempotent (a mask is never masked again), runs in time linear
//! in the text, and borrows the text when nothing in it is masked. The
//! TypeScript teammate runs the same algorithm over a checked copy of
//! `shapes.json`, and both run `fixtures.json`.
//!
//! ```
//! // Split so no secret scanner sees a whole token here.
//! let text = format!("token xox{}", "b-1234567890-abcdefghij");
//! let masked = secret_masking::mask(&text);
//! assert_eq!(masked.text, "token xoxb-…[redacted 21 chars]");
//! assert_eq!(masked.count, 1);
//! ```

#![deny(missing_docs)]

mod known;
mod random;
mod shapes;
mod table;
#[cfg(test)]
mod test;

pub use table::{SHAPES_JSON, SecretKind};

use std::borrow::Cow;

/// What every mask starts with. No secret starts with it, so a mask is
/// never masked again.
pub const MASK_START: &str = "…[redacted";

/// The character a mask starts with, which no shape's secret holds.
const ELLIPSIS: char = '…';

/// Text with its secrets masked, and how many were.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Masked<'text> {
    /// The text, borrowed when nothing in it was masked.
    pub text: Cow<'text, str>,
    /// How many secrets were masked.
    pub count: usize,
}

/// A secret known by its value, masked wherever it appears.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KnownSecret<'secret> {
    /// What the secret is called (`SLACK_TOKEN`), shown in its mask.
    pub name: Option<&'secret str>,
    /// The value. One shorter than the table's `known.shortest` reads as
    /// ordinary text too often, and is not masked.
    pub value: &'secret str,
}

/// A masker that also knows some secrets by value.
#[derive(Debug, Clone, Default)]
pub struct Masker<'secret> {
    /// Longest first, so a secret containing another is masked whole.
    known: Vec<KnownSecret<'secret>>,
}

impl<'secret> Masker<'secret> {
    /// A masker for `known`, besides the shapes every masker finds.
    pub fn new(known: impl IntoIterator<Item = KnownSecret<'secret>>) -> Self {
        Self {
            known: known::prepare(known),
        }
    }

    /// `text` with only the known secrets masked (`…[redacted NAME]`), and
    /// nothing else: for text whose structure must survive (JSON parsed and
    /// masked again after).
    pub fn mask_known<'text>(&self, text: &'text str) -> Masked<'text> {
        known::mask(text, &self.known)
    }

    /// `text` with its secrets masked: the known ones first, then known
    /// shapes, then random-looking strings.
    pub fn mask<'text>(&self, text: &'text str) -> Masked<'text> {
        self.mask_labelled(text, "")
    }

    /// Like [`Masker::mask`], for text that sits under `label` (an object's
    /// key, `api_key`): when the label names a secret, hex in the text is
    /// masked too.
    pub fn mask_labelled<'text>(&self, text: &'text str, label: &str) -> Masked<'text> {
        let known = known::mask(text, &self.known);
        let shaped = shapes::mask(&known.text);
        let random = random::mask(&shaped.text, label);
        let count = known.count + shaped.count + random.count;
        if count == 0 {
            return Masked {
                text: Cow::Borrowed(text),
                count,
            };
        }

        Masked {
            text: Cow::Owned(random.text.into_owned()),
            count,
        }
    }
}

/// A secret of a known shape, found in a text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoundSecret<'text> {
    /// Which shape it has.
    pub kind: SecretKind,
    /// The part a mask keeps (`xoxb-`, `Authorization: Bearer `).
    pub hint: &'text str,
    /// The part a mask hides.
    pub secret: &'text str,
}

/// Every secret of a known shape in `text`, in order, without masking
/// anything: for a tool that replaces them its own way (the agent-fold
/// fixture sanitizer gives each a distinct placeholder). A secret may sit in
/// another's hint (a token in a URL's scheme). Random-looking strings are
/// not looked for.
pub fn find_shapes(text: &str) -> Vec<FoundSecret<'_>> {
    shapes::scan(text)
        .into_iter()
        .map(|found| FoundSecret {
            kind: found.kind,
            hint: &text[found.range.start..found.secret_start],
            secret: &text[found.secret_start..found.range.end],
        })
        .collect()
}

/// `text` with its secrets masked: known shapes, then random-looking strings.
pub fn mask(text: &str) -> Masked<'_> {
    Masker::default().mask(text)
}

/// [`mask`] for text under `label`; see [`Masker::mask_labelled`].
pub fn mask_labelled<'text>(text: &'text str, label: &str) -> Masked<'text> {
    Masker::default().mask_labelled(text, label)
}

/// The mask for `secret`, after the `hint` that is kept.
fn masked_as(hint: &str, secret: &str) -> String {
    let length = secret.encode_utf16().count();
    format!("{hint}{MASK_START} {length} chars]")
}

/// Appends `text` with each of `replacements` (sorted, disjoint byte ranges
/// and what goes there) put in.
fn replaced(text: &str, replacements: Vec<(std::ops::Range<usize>, String)>) -> String {
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (range, replacement) in replacements {
        out.push_str(&text[from..range.start]);
        out.push_str(&replacement);
        from = range.end;
    }
    out.push_str(&text[from..]);
    out
}
