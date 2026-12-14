//! Model release channels: a channel is a line of models (Opus, Sonnet, GPT
//! Astra, ...) whose newest release in a catalog stands for it. The web
//! selector's registry (`apps/web/src/lib/core/component/AI/constant/model-channels.ts`)
//! lists the same channels; keep the two in step.
//!
//! Lifecycle comes from channels, not from a list of ids:
//! - a release older than its channel's provider floor is retired by the
//!   provider (the API refuses it), so the router refuses it first;
//! - a release missing from Macro's catalog was dropped from it, and a saved
//!   selection of one runs on its channel's current release in that catalog.

use std::cmp::Ordering;
use std::fmt;

#[cfg(test)]
mod test;

/// A line of models that follows its newest release.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelChannel {
    /// Claude Opus.
    Opus,
    /// Claude Sonnet.
    Sonnet,
    /// Claude Haiku.
    Haiku,
    /// Claude Fable.
    Fable,
    /// GPT Astra.
    Astra,
    /// GPT Sol.
    Sol,
    /// GPT Terra.
    Terra,
    /// GPT Luna.
    Luna,
    /// Gemini Hydrogen.
    Hydrogen,
    /// Gemini Neon.
    Neon,
    /// Gemini Carbon.
    Carbon,
}

const CHANNELS: [ModelChannel; 11] = [
    ModelChannel::Opus,
    ModelChannel::Sonnet,
    ModelChannel::Haiku,
    ModelChannel::Fable,
    ModelChannel::Astra,
    ModelChannel::Sol,
    ModelChannel::Terra,
    ModelChannel::Luna,
    ModelChannel::Hydrogen,
    ModelChannel::Neon,
    ModelChannel::Carbon,
];

impl ModelChannel {
    /// The word that names the line in model ids.
    const fn keyword(self) -> &'static str {
        match self {
            Self::Opus => "opus",
            Self::Sonnet => "sonnet",
            Self::Haiku => "haiku",
            Self::Fable => "fable",
            Self::Astra => "astra",
            Self::Sol => "sol",
            Self::Terra => "terra",
            Self::Luna => "luna",
            Self::Hydrogen => "hydrogen",
            Self::Neon => "neon",
            Self::Carbon => "carbon",
        }
    }

    /// The provider segment of the line's routed ids.
    const fn provider(self) -> &'static str {
        match self {
            Self::Opus | Self::Sonnet | Self::Haiku | Self::Fable => "anthropic",
            Self::Astra | Self::Sol | Self::Terra | Self::Luna => "openai",
            Self::Hydrogen | Self::Neon | Self::Carbon => "google",
        }
    }

    /// The oldest release the provider still serves: every older release of
    /// the line is retired upstream. From the claude-api skill's model
    /// tables (2026-12-07): Anthropic retired Sonnet 4.5 and older, Opus 4.1
    /// and older, and Haiku 3.5 and older.
    const fn provider_floor(self) -> Option<&'static [u32]> {
        match self {
            Self::Sonnet => Some(&[4, 6]),
            Self::Opus | Self::Haiku => Some(&[4, 5]),
            Self::Fable
            | Self::Astra
            | Self::Sol
            | Self::Terra
            | Self::Luna
            | Self::Hydrogen
            | Self::Neon
            | Self::Carbon => None,
        }
    }
}

impl fmt::Display for ModelChannel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Opus => "Claude Opus",
            Self::Sonnet => "Claude Sonnet",
            Self::Haiku => "Claude Haiku",
            Self::Fable => "Claude Fable",
            Self::Astra => "GPT Astra",
            Self::Sol => "GPT Sol",
            Self::Terra => "GPT Terra",
            Self::Luna => "GPT Luna",
            Self::Hydrogen => "Gemini Hydrogen",
            Self::Neon => "Gemini Neon",
            Self::Carbon => "Gemini Carbon",
        })
    }
}

/// Ids from before their line had a channel name, and the channel that
/// continues each. Every other id finds its channel from its own name.
const LEGACY_LINES: &[(&str, ModelChannel)] = &[
    ("openai/gpt-5.6", ModelChannel::Sol),
    ("openai/gpt-5.5", ModelChannel::Sol),
    ("openai/gpt-5.6-mini", ModelChannel::Luna),
    ("openai/gpt-5-mini", ModelChannel::Luna),
    ("google/gemini-3.8-flash", ModelChannel::Hydrogen),
];

/// Words that may surround a channel keyword in a member's id.
const VENDOR_WORDS: &[&str] = &["claude", "gpt", "gemini", "latest"];

/// A model's place in a channel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Membership {
    /// Its channel.
    pub channel: ModelChannel,
    /// Its release (`[4, 5]` for Sonnet 4.5); empty for an id with none.
    pub version: Vec<u32>,
}

/// The channel `model` is a release of, read from its id: a routed
/// `provider/model` id or a bare provider id. A dated snapshot
/// (`claude-sonnet-4-5-20250929`) and a `-latest` alias read as their
/// release. Any word besides the keyword, vendor words and the one version
/// (`mini`, `flash`, `fast`) makes it a variant outside every channel.
#[must_use]
pub fn channel_of(model: &str) -> Option<Membership> {
    let model = model.trim().to_ascii_lowercase();
    let (provider, name) = match model.split_once('/') {
        Some((provider, name)) => (Some(provider), name),
        None => (None, model.as_str()),
    };

    let mut words: Vec<String> = Vec::new();
    for token in name.split(['-', '_']).filter(|token| !token.is_empty()) {
        let is_number = token.bytes().all(|b| b.is_ascii_digit());
        // A release date is plumbing, not a version.
        if is_number && token.len() >= 6 {
            continue;
        }
        match words.last_mut() {
            Some(previous) if is_number && is_version(previous) => {
                previous.push('.');
                previous.push_str(token);
            }
            _ => words.push(token.to_owned()),
        }
    }

    let mut channels = CHANNELS
        .iter()
        .filter(|channel| words.iter().any(|word| word == channel.keyword()));
    let channel = *channels.next()?;
    if channels.next().is_some() || provider.is_some_and(|p| p != channel.provider()) {
        return None;
    }

    let mut version = None;
    for word in &words {
        if word == channel.keyword() || VENDOR_WORDS.contains(&word.as_str()) {
            continue;
        }
        if !is_version(word) || version.is_some() {
            return None;
        }
        version = Some(
            word.split('.')
                .map(str::parse)
                .collect::<Result<Vec<u32>, _>>()
                .ok()?,
        );
    }
    Some(Membership {
        channel,
        version: version.unwrap_or_default(),
    })
}

fn is_version(word: &str) -> bool {
    !word.is_empty()
        && word
            .split('.')
            .all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The channel whose current release a selection of `model` runs on: its own
/// channel, or the one that continues a legacy id.
#[must_use]
pub fn line_of(model: &str) -> Option<ModelChannel> {
    channel_of(model)
        .map(|membership| membership.channel)
        .or_else(|| {
            LEGACY_LINES
                .iter()
                .find_map(|(id, channel)| (*id == model.trim()).then_some(*channel))
        })
}

/// The channel of a release its provider retired, if `model` is one.
#[must_use]
pub fn provider_retired(model: &str) -> Option<ModelChannel> {
    let membership = channel_of(model)?;
    let floor = membership.channel.provider_floor()?;
    (!membership.version.is_empty() && compare(&membership.version, floor).is_lt())
        .then_some(membership.channel)
}

/// The release that stands for `channel` in `catalog`: its highest version,
/// the shorter id (an alias over a dated snapshot) on a tie. `None` when the
/// catalog has no member.
#[must_use]
pub fn latest_in_channel<'c>(channel: ModelChannel, catalog: &[&'c str]) -> Option<&'c str> {
    let mut latest: Option<(&'c str, Vec<u32>)> = None;
    for &model in catalog {
        let Some(membership) = channel_of(model).filter(|m| m.channel == channel) else {
            continue;
        };
        let newer = latest.as_ref().is_none_or(|(id, version)| {
            match compare(&membership.version, version) {
                Ordering::Greater => true,
                Ordering::Equal => model.len() < id.len(),
                Ordering::Less => false,
            }
        });
        if newer {
            latest = Some((model, membership.version));
        }
    }
    latest.map(|(model, _)| model)
}

/// The model a selection runs on, given the catalog Macro offers: the
/// selection itself while the catalog lists it, otherwise its channel's
/// current release in the catalog (a release dropped from the catalog or
/// retired by its provider). A model outside every channel stays as it is.
#[must_use]
pub fn current_model<'a>(model: &'a str, catalog: &[&'a str]) -> &'a str {
    if catalog.contains(&model) {
        return model;
    }
    line_of(model)
        .and_then(|channel| latest_in_channel(channel, catalog))
        .unwrap_or(model)
}

fn compare(a: &[u32], b: &[u32]) -> Ordering {
    (0..a.len().max(b.len()))
        .map(|i| a.get(i).unwrap_or(&0).cmp(b.get(i).unwrap_or(&0)))
        .find(|ordering| ordering.is_ne())
        .unwrap_or(Ordering::Equal)
}
