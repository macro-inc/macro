//! The in-app path a private link opens.

use super::PrivateLinkError;
use nom::{
    IResult, Parser,
    bytes::complete::{tag, take_while, take_while1},
    combinator::{all_consuming, opt},
    multi::{many1, separated_list1},
    sequence::preceded,
};

/// Longest path accepted, query included.
const MAX_PATH_BYTES: usize = 2048;

/// Query keys that say where on an item's page to open, which a link keeps.
/// Every other key is dropped: some start something when a page opens
/// (`join_call` joins a call), and none of them is a place.
const LOCATION_KEYS: &[&str] = &[
    // Documents and their comments.
    "node_id",
    "location",
    "comment_id",
    // Channel messages and threads.
    "channel_message_id",
    "channel_thread_id",
    // Email messages.
    "email_message_id",
    // Call transcripts and chat.
    "call_transcript_id",
    "call_message_id",
    // PDF positions and annotations.
    "pdf_page_number",
    "pdf_page_y",
    "pdf_page_x",
    "pdf_width",
    "pdf_height",
    "pdf_ann_id",
    // Canvas viewports.
    "canvas_x",
    "canvas_y",
    "canvas_scale",
    // Database tables, views and rows.
    "tableId",
    "viewId",
    "rowId",
];

/// The prefix of a pane's own view state (`s0.<namespace>.<field>`), which
/// the router reads as where the pane is, never as an action.
const PANE_SEARCH_PREFIX: &str = "s0.";

/// A path inside the web app, relative to `/app`: `/md/<id>`,
/// `/channel/<id>?channel_message_id=<id>`. Only the app's own pages, and only one that
/// names the linked item's id, so a link can't be pointed somewhere else. The
/// web app checks it again against its route table before opening it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppPath(String);

impl AppPath {
    /// The path, when it is a single in-app path with one segment equal to
    /// `entity_id`.
    pub fn parse(path: &str, entity_id: &str) -> Result<Self, PrivateLinkError> {
        let invalid = PrivateLinkError::BadRequest("The path is not an in-app path to this item");
        if path.len() > MAX_PATH_BYTES {
            return Err(invalid);
        }

        let (segments, query) = all_consuming(path_parts)
            .parse(path)
            .map(|(_, parts)| parts)
            .map_err(|_| invalid)?;
        let decoded = segments
            .into_iter()
            .map(|segment| urlencoding::decode(segment).map(|s| s.into_owned()))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| PrivateLinkError::BadRequest("The path is not valid UTF-8"))?;

        // `.` and `..` resolve to another page once a browser normalises the
        // URL, and `~` starts another pane of a split layout.
        let escapes = decoded
            .iter()
            .any(|segment| matches!(segment.as_str(), "." | ".." | "~"));
        let names_entity = decoded.iter().any(|segment| segment == entity_id);
        if escapes || !names_entity {
            return Err(PrivateLinkError::BadRequest(
                "The path is not an in-app path to this item",
            ));
        }

        let segments_end = path.find('?').unwrap_or(path.len());
        let mut kept = path[..segments_end].to_owned();
        let location = query
            .unwrap_or_default()
            .into_iter()
            .filter(|(key, _)| LOCATION_KEYS.contains(key) || key.starts_with(PANE_SEARCH_PREFIX))
            .map(|(key, value)| match value {
                Some(value) => format!("{key}={value}"),
                None => key.to_owned(),
            })
            .collect::<Vec<_>>();
        if !location.is_empty() {
            kept.push('?');
            kept.push_str(&location.join("&"));
        }

        Ok(Self(kept))
    }

    /// A stored path, which was checked when the link was made.
    pub fn from_stored(path: String) -> Self {
        Self(path)
    }

    /// The path as given.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// Characters a path segment may hold: unreserved and percent escapes. No
/// `:` (no scheme can hide in a segment), no `/`, `?`, `#` or `\`.
fn is_segment_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '~' | '%')
}

/// Characters a query key or value may hold; no `#`, so there is no
/// fragment, and no `&` or `=`, which separate them.
fn is_query_char(c: char) -> bool {
    c.is_ascii_graphic() && !matches!(c, '#' | '\\' | '&' | '=')
}

/// One `key` or `key=value` of a query.
type QueryPair<'a> = (&'a str, Option<&'a str>);

/// `/a/b?k=v&k2`: one or more segments after slashes, then an optional query
/// of `&`-separated keys with optional values.
fn path_parts(input: &str) -> IResult<&str, (Vec<&str>, Option<Vec<QueryPair<'_>>>)> {
    let pair = (
        take_while1(is_query_char),
        opt(preceded(tag("="), take_while(is_query_char))),
    );
    (
        many1(preceded(tag("/"), take_while1(is_segment_char))),
        opt(preceded(tag("?"), separated_list1(tag("&"), pair))),
    )
        .parse(input)
}
