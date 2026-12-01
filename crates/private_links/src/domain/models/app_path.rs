//! The in-app path a private link opens.

use super::PrivateLinkError;
use nom::{
    IResult, Parser,
    bytes::complete::{tag, take_while, take_while1},
    combinator::{all_consuming, opt},
    multi::many1,
    sequence::preceded,
};

/// Longest path accepted, query included.
const MAX_PATH_BYTES: usize = 2048;

/// A path inside the web app, relative to `/app`: `/md/<id>`,
/// `/channel/<id>?message=<id>`. Only the app's own pages, and only one that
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

        let (segments, _query) = all_consuming(path_parts)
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

        Ok(Self(path.to_owned()))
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

/// Characters a query may hold; no `#`, so there is no fragment.
fn is_query_char(c: char) -> bool {
    c.is_ascii_graphic() && c != '#' && c != '\\'
}

/// `/a/b?query`: one or more segments after slashes, then an optional query.
fn path_parts(input: &str) -> IResult<&str, (Vec<&str>, Option<&str>)> {
    (
        many1(preceded(tag("/"), take_while1(is_segment_char))),
        opt(preceded(tag("?"), take_while(is_query_char))),
    )
        .parse(input)
}
