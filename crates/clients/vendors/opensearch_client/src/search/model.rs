#[cfg(test)]
mod test;

use std::{collections::HashMap, fmt::Display};

use crate::search::{
    calendar_events::{ATTENDEE_NAMES_KEY, ATTENDEES_KEY, ORGANIZER_KEY, ORGANIZER_NAMES_KEY},
    channels::{LINKS_KEY, link_as_written},
    query::Keys,
};
pub use opensearch_types::search::model::{
    AgentSessionAuthor, Highlight, SearchGotoAgentSession, SearchGotoCallRecord, SearchGotoChannel,
    SearchGotoChat, SearchGotoContent, SearchGotoDocument, SearchGotoEmail, SearchHit,
};

/// Injects `fragment_size` into every highlight field config in the query JSON.
/// The `opensearch_query_builder` crate doesn't support `fragment_size` natively,
/// so we patch the serialized JSON after building.
pub(crate) fn inject_fragment_size(query: &mut serde_json::Value, fragment_size: u32) {
    if let Some(fields) = query
        .pointer_mut("/highlight/fields")
        .and_then(|v| v.as_object_mut())
    {
        for (_name, config) in fields.iter_mut() {
            if let Some(obj) = config.as_object_mut() {
                obj.insert(
                    "fragment_size".to_string(),
                    serde_json::json!(fragment_size),
                );
            }
        }
    }
}

/// Excludes `content` from `_source` in the query JSON. The content field is
/// only needed in highlights, not in the raw source — excluding it cuts ~40%
/// of the OpenSearch response payload. Agent-session parents' record of their
/// children (`indexed_messages`, `pending_messages`) is excluded too: it grows
/// with the session and only the indexer reads it.
pub(crate) fn exclude_source_content(query: &mut serde_json::Value) {
    if let Some(obj) = query.as_object_mut() {
        obj.insert(
            "_source".to_string(),
            serde_json::json!({"excludes": ["content", LINKS_KEY, "indexed_messages", "pending_messages"]}),
        );
    }
}

const MAX_VISIBLE_FRAGMENT_CHARS: usize = 1000;
const OPEN_TAG: &str = "<macro_em>";
const CLOSE_TAG: &str = "</macro_em>";
const CHARS_BEFORE_HIGHLIGHT: usize = 200;

/// Merges adjacent highlight spans separated only by `@` into a single span.
/// The `plain` highlighter wraps each matched token individually, so a hit on
/// `hutch@macro.com` comes back as
/// `<macro_em>hutch</macro_em>@<macro_em>macro.com</macro_em>`. Merging across
/// `@` renders it as `<macro_em>hutch@macro.com</macro_em>`, which reads as
/// one email address.
pub(crate) fn merge_highlights_across_at(fragment: &str) -> String {
    fragment.replace(&format!("{CLOSE_TAG}@{OPEN_TAG}"), "@")
}

fn normalize_highlight_fragment(fragment: &str) -> String {
    let stripped: String = fragment
        .chars()
        .filter(|&c| {
            !matches!(c,
                '\u{2800}'..='\u{28FF}' | '\u{200B}'..='\u{200F}' |
                '\u{2028}'..='\u{202F}' | '\u{2060}'..='\u{206F}' |
                '\u{FEFF}' | '\u{00AD}' | '\u{034F}'
            )
        })
        .collect();

    let mut prev_space = false;
    let normalized: String = stripped
        .chars()
        .filter_map(|c| {
            if c == '\n' || c == '\r' || c.is_whitespace() {
                if prev_space {
                    return None;
                }
                prev_space = true;
                Some(' ')
            } else {
                prev_space = false;
                Some(c)
            }
        })
        .collect();

    let merged = merge_highlights_across_at(normalized.trim());
    window_around_highlight(&merged, MAX_VISIBLE_FRAGMENT_CHARS)
}

/// Returns a window of `max_chars` visible characters around the first
/// `<macro_em>` highlight tag. If the highlight is near the start, the window
/// starts from the beginning. Otherwise, the front is trimmed (on a word
/// boundary) to keep the highlight visible. If no highlight tag is found,
/// truncates from the start.
fn window_around_highlight(s: &str, max_chars: usize) -> String {
    let tag_byte_pos = match s.find(OPEN_TAG) {
        Some(pos) => pos,
        None => return truncate_preserving_tags(s, max_chars),
    };

    let visible_before_tag = s[..tag_byte_pos]
        .replace(CLOSE_TAG, "")
        .replace(OPEN_TAG, "")
        .chars()
        .count();

    if visible_before_tag <= CHARS_BEFORE_HIGHLIGHT {
        return truncate_preserving_tags(s, max_chars);
    }

    let target_visible_skip = visible_before_tag.saturating_sub(CHARS_BEFORE_HIGHLIGHT);
    let prefix = &s[..tag_byte_pos];
    let no_tags = prefix.replace(OPEN_TAG, "").replace(CLOSE_TAG, "");
    let skip_byte_len: usize = no_tags
        .chars()
        .take(target_visible_skip)
        .map(|c| c.len_utf8())
        .sum();

    let cut_point = find_tag_aware_byte_offset(prefix, skip_byte_len);

    let after_cut = &s[cut_point..];
    let word_break = after_cut
        .find(|c: char| c.is_whitespace())
        .map(|i| i + 1)
        .unwrap_or(0);

    let windowed = &after_cut[word_break..];
    let truncated = truncate_preserving_tags(windowed, max_chars);
    format!("...{truncated}")
}

/// Maps a visible-char byte length to the actual byte offset in text that may
/// contain `<macro_em>` / `</macro_em>` tags (skipping tag bytes).
fn find_tag_aware_byte_offset(s: &str, visible_byte_len: usize) -> usize {
    let mut visible_bytes = 0;
    let mut byte_offset = 0;
    while byte_offset < s.len() {
        if s[byte_offset..].starts_with(OPEN_TAG) {
            byte_offset += OPEN_TAG.len();
            continue;
        }
        if s[byte_offset..].starts_with(CLOSE_TAG) {
            byte_offset += CLOSE_TAG.len();
            continue;
        }
        if visible_bytes >= visible_byte_len {
            break;
        }
        let c = s[byte_offset..].chars().next().unwrap();
        visible_bytes += c.len_utf8();
        byte_offset += c.len_utf8();
    }
    byte_offset
}

/// Truncates a highlight fragment to `max_chars` visible characters (excluding
/// `<macro_em>`/`</macro_em>` tags from the count). If truncation lands inside
/// an open tag, the closing tag is appended. Adds "..." when truncated.
fn truncate_preserving_tags(s: &str, max_chars: usize) -> String {
    let mut result = String::new();
    let mut visible_count = 0;
    let mut inside_tag = false;
    let mut chars = s.chars().peekable();

    while let Some(&c) = chars.peek() {
        if visible_count >= max_chars {
            break;
        }

        if c == '<' {
            let rest: String = chars.clone().collect();
            if rest.starts_with(OPEN_TAG) {
                for _ in 0..OPEN_TAG.len() {
                    result.push(chars.next().unwrap());
                }
                inside_tag = true;
                continue;
            } else if rest.starts_with(CLOSE_TAG) {
                for _ in 0..CLOSE_TAG.len() {
                    result.push(chars.next().unwrap());
                }
                inside_tag = false;
                continue;
            }
        }

        result.push(c);
        visible_count += 1;
        chars.next();
    }

    if visible_count >= max_chars && chars.peek().is_some() {
        if inside_tag {
            result.push_str(CLOSE_TAG);
        }
        result.push_str("...");
    }

    result
}

/// macro open/close tags for highlight matches
#[derive(Debug, PartialEq)]
pub(crate) enum MacroEm {
    /// Open tag <macro_em>
    Open,
    /// Close tag </macro_em>
    Close,
}

impl Display for MacroEm {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Open => write!(f, "<macro_em>"),
            Self::Close => write!(f, "</macro_em>"),
        }
    }
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Hit<T> {
    /// Physical index this hit came from, e.g. `documents_v2`. Kept for
    /// diagnostics only — it is a deployment detail on a naming convention
    /// nothing enforces, so it must not be used to identify the entity.
    #[serde(rename = "_index")]
    pub index: String,
    /// Names of the query clauses this hit matched. The unified query gives
    /// each entity's clause a filter named after that entity, which is how a
    /// hit is resolved to a type. Absent when the query named no clauses.
    #[serde(default)]
    pub matched_queries: Vec<String>,
    #[serde(rename = "_score")]
    pub score: Option<f64>,
    #[serde(rename = "_source")]
    pub source: T,
    /// Highlights may or may not be present since we could match
    /// purely on the title of the item
    pub highlight: Option<HashMap<String, Vec<String>>>,
    /// `inner_hits` come back attached to a parent hit when the query
    /// used `has_child` (the documents join shape). Kept as raw JSON
    /// because the structure is per-has_child-clause and only the
    /// documents branch consumes it today.
    #[serde(default)]
    pub inner_hits: Option<serde_json::Value>,
}

pub(crate) fn parse_highlight_hit(
    highlight: HashMap<String, Vec<String>>,
    keys: Keys,
) -> Highlight {
    // The highlight on the user id
    let user_id = highlight
        .get("user_id")
        .and_then(|v| v.first())
        .map(|v| v.to_string());

    // If the user id is not present we should try the owner_id which is the
    // user field in documents index
    let user_id = if user_id.is_none() {
        highlight
            .get("owner_id")
            .and_then(|v| v.first())
            .map(|v| v.to_string())
    } else {
        user_id
    };

    Highlight {
        user_id,
        // A calendar event found only through another copy's title has its
        // match under `source_names`, so that stands in for the name.
        name: highlight
            .get(keys.title_key)
            .or_else(|| highlight.get("source_names"))
            .and_then(|v| v.first())
            .map(|v| v.to_string()),
        // A channel message found only through a link it shares has its
        // match under `links`, so that link stands in for the text, and a
        // calendar event found through a person on it shows that person.
        content: match highlight.get(keys.content_key) {
            Some(fragments) => fragments
                .iter()
                .map(|f| normalize_highlight_fragment(f))
                .collect(),
            None => match highlight.get(LINKS_KEY) {
                Some(links) => links
                    .iter()
                    .map(|f| normalize_highlight_fragment(&link_as_written(f)))
                    .collect(),
                None => calendar_people_matched(&highlight),
            },
        },
        sender: highlight
            .get("sender_name")
            .or_else(|| highlight.get("sender"))
            .and_then(|v| v.first())
            .map(|v| v.to_string()),
        recipients: highlight
            .get("recipient_names")
            .or_else(|| highlight.get("recipients"))
            .map(|v| v.to_vec())
            .unwrap_or_default(),
        cc: highlight
            .get("cc_names")
            .or_else(|| highlight.get("cc"))
            .map(|v| v.to_vec())
            .unwrap_or_default(),
        bcc: highlight
            .get("bcc_names")
            .or_else(|| highlight.get("bcc"))
            .map(|v| v.to_vec())
            .unwrap_or_default(),
    }
}

/// The guests and organizer a calendar event was found by, each once: by
/// name where a name matched, as a sender's name stands in for their address,
/// else by address. The organizer is usually a guest too, under the same
/// name.
fn calendar_people_matched(highlight: &HashMap<String, Vec<String>>) -> Vec<String> {
    let matched = |keys: [&str; 2]| -> Vec<String> {
        let mut people: Vec<String> = Vec::new();
        for person in keys.iter().filter_map(|key| highlight.get(*key)).flatten() {
            let person = normalize_highlight_fragment(person);
            if !people.contains(&person) {
                people.push(person);
            }
        }
        people
    };
    let names = matched([ORGANIZER_NAMES_KEY, ATTENDEE_NAMES_KEY]);
    if !names.is_empty() {
        return names;
    }
    matched([ORGANIZER_KEY, ATTENDEES_KEY])
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Total {
    pub value: i64,
    pub relation: String,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Hits<T> {
    pub total: Total,
    pub max_score: Option<f64>,
    pub hits: Vec<Hit<T>>,
}

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct Shards {
    pub total: i32,
    pub successful: i32,
    pub skipped: i32,
    pub failed: i32,
    /// Per-shard failure details, present only when `failed > 0`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub failures: Vec<serde_json::Value>,
}

pub(crate) type DefaultSearchResponse<T> = SearchResponse<T>;

#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct SearchResponse<T> {
    pub hits: Hits<T>,
    pub took: i32,
    pub timed_out: bool,
    pub _shards: Shards,
    /// Per-phase milliseconds, returned only when the request asks for
    /// `phase_took`.
    #[serde(default)]
    pub phase_took: Option<PhaseTook>,
}

/// Wall time of the query and fetch phases of one search, in milliseconds,
/// as the coordinating node measured them.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct PhaseTook {
    pub query: u64,
    pub fetch: u64,
}

impl<T> SearchResponse<T> {
    /// OpenSearch returns HTTP 200 with partial results when individual
    /// shards fail their query or fetch phase, so every hit on a failed
    /// shard is silently absent unless callers check `_shards`.
    pub(crate) fn warn_on_shard_failures(&self, operation: crate::error::OpensearchOperation) {
        if self._shards.failed > 0 {
            tracing::warn!(
                %operation,
                failed = self._shards.failed,
                total = self._shards.total,
                failures = ?self._shards.failures,
                "opensearch returned partial results: some shards failed"
            );
        }
    }
}
