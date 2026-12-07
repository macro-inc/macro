//! `{placeholder}` templates for hosts, paths and URLs, and the strict patterns
//! their values must match.
//!
//! The rule that keeps the host lock tight: a placeholder fills one whole DNS
//! label or one whole path segment, never part of one, and its value must match
//! a pattern with no `.`, `/`, `:`, `@`, `?` or `#` in it (a path segment may
//! hold `.`, but never be `.` or `..`). So `{shop}.myshopify.com` can only ever
//! become `<one label>.myshopify.com`. Values are checked when they are typed,
//! when they come back from an API, and again every time they are used, because
//! config is read back from the database.

use std::collections::BTreeMap;

use url::Url;

use super::{invalid, value};
use crate::model::Result;

/// What a placeholder's value may look like. Ordered strictest first; a name
/// used in several places gets the strictest kind among them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ValueKind {
    /// 1 to 20 digits: a GitHub `installation_id`.
    Numeric,
    /// One DNS label: `[a-z0-9-]`, 1 to 63, no leading or trailing `-`.
    /// Anything that fills part of a host.
    Label,
    /// One path segment: `[A-Za-z0-9._~-]`, 1 to 128, never `.` or `..`.
    /// Anything that fills part of a path, e.g. an Atlassian `cloud_id`.
    Segment,
    /// Printable text up to 256 characters. Values used in no URL.
    Text,
}

impl ValueKind {
    pub(crate) fn check(self, v: &str) -> bool {
        match self {
            ValueKind::Numeric => {
                (1..=20).contains(&v.len()) && v.bytes().all(|b| b.is_ascii_digit())
            }
            ValueKind::Label => is_label(v),
            ValueKind::Segment => {
                (1..=128).contains(&v.len())
                    && v != "."
                    && v != ".."
                    && v.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._~-".contains(&b))
            }
            ValueKind::Text => {
                (1..=256).contains(&v.chars().count()) && !v.chars().any(char::is_control)
            }
        }
    }

    /// Prepares a value a person typed: trims it, and lowercases it if it fills
    /// a host (people type "Cool-Shop"). Nothing else is changed.
    pub(crate) fn tidy(self, v: &str) -> String {
        let v = v.trim();
        if self <= ValueKind::Label {
            v.to_ascii_lowercase()
        } else {
            v.to_owned()
        }
    }

    pub(crate) fn checked(self, name: &str, v: &str) -> Result<()> {
        if self.check(v) {
            Ok(())
        } else {
            Err(invalid(format!(
                "`{name}` is not a valid {}",
                self.describe()
            )))
        }
    }

    pub(crate) fn describe(self) -> &'static str {
        match self {
            ValueKind::Numeric => "number",
            ValueKind::Label => "name (lowercase letters, digits and dashes)",
            ValueKind::Segment => "ID (letters, digits, `.`, `_`, `~`, `-`)",
            ValueKind::Text => "value",
        }
    }
}

pub(crate) fn is_label(v: &str) -> bool {
    (1..=63).contains(&v.len())
        && !v.starts_with('-')
        && !v.ends_with('-')
        && v.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// A fixed DNS name such as `gmail.googleapis.com`: lowercase labels, at
/// least two of them, no trailing dot, not an IP address.
pub(crate) fn is_host_name(v: &str) -> bool {
    let labels: Vec<&str> = v.split('.').collect();
    labels.len() >= 2
        && labels.iter().all(|l| is_label(l))
        && labels
            .last()
            .is_some_and(|tld| tld.bytes().any(|b| b.is_ascii_lowercase()))
}

/// A placeholder or config name: `[a-z][a-z0-9_]*`, up to 64.
pub(crate) fn is_name(v: &str) -> bool {
    (1..=64).contains(&v.len())
        && v.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && v.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// One label or segment: literal text, or exactly one placeholder.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Lit(String),
    Var(String),
}

/// `{name}` as a whole piece, literal text with no braces, or an error.
fn piece(s: &str, what: &str) -> std::result::Result<Piece, String> {
    if let Some(name) = s.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        return if is_name(name) {
            Ok(Piece::Var(name.into()))
        } else {
            Err(format!("bad placeholder name `{{{name}}}`"))
        };
    }
    if s.contains('{') || s.contains('}') {
        return Err(format!("a placeholder must fill a whole {what}: `{s}`"));
    }
    Ok(Piece::Lit(s.into()))
}

fn fill_piece(p: &Piece, values: &BTreeMap<String, String>, kind: ValueKind) -> Result<String> {
    match p {
        Piece::Lit(s) => Ok(s.clone()),
        Piece::Var(name) => {
            let v = value(values, name)?;
            kind.checked(name, v)?;
            Ok(v.to_owned())
        }
    }
}

fn vars(pieces: &[Piece]) -> impl Iterator<Item = &str> {
    pieces.iter().filter_map(|p| match p {
        Piece::Var(v) => Some(v.as_str()),
        Piece::Lit(_) => None,
    })
}

/// A host such as `{shop}.myshopify.com`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct HostPattern(Vec<Piece>);

impl HostPattern {
    /// Each label is literal or a whole placeholder, and the last two labels are
    /// literal, so a value can never choose the registrable domain
    /// (`{shop}.com` is refused).
    pub(crate) fn parse(s: &str) -> std::result::Result<Self, String> {
        let labels = s
            .split('.')
            .map(|l| piece(l, "label"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for l in &labels {
            if let Piece::Lit(l) = l
                && !is_label(l)
            {
                return Err(format!(
                    "`{l}` is not a lowercase DNS label (no ports, users or paths)"
                ));
            }
        }
        let fixed_tail = labels
            .iter()
            .rev()
            .take_while(|l| matches!(l, Piece::Lit(_)))
            .count();
        if fixed_tail < 2 {
            return Err(format!("`{s}` must end in at least two literal labels"));
        }
        Ok(HostPattern(labels))
    }

    pub(crate) fn vars(&self) -> impl Iterator<Item = &str> {
        vars(&self.0)
    }

    pub(crate) fn fill(&self, values: &BTreeMap<String, String>) -> Result<String> {
        let labels = self
            .0
            .iter()
            .map(|p| fill_piece(p, values, ValueKind::Label))
            .collect::<Result<Vec<_>>>()?;
        Ok(labels.join("."))
    }
}

/// A path prefix such as `/ex/jira/{cloud_id}`. Empty means none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PathTemplate(Vec<Piece>);

impl PathTemplate {
    pub(crate) fn parse(s: &str) -> std::result::Result<Self, String> {
        if s.is_empty() {
            return Ok(PathTemplate::default());
        }
        let Some(rest) = s.strip_prefix('/') else {
            return Err(format!("`{s}` must start with `/`"));
        };
        let segs = rest
            .split('/')
            .map(|g| piece(g, "segment"))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        for g in &segs {
            if let Piece::Lit(g) = g {
                let ok = !g.is_empty()
                    && g != "."
                    && g != ".."
                    && !g.to_ascii_lowercase().contains("%2e")
                    && g.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._~-!$&'()*+,;=:@%".contains(&b));
                if !ok {
                    return Err(format!("bad path segment `{g}` in `{s}`"));
                }
            }
        }
        Ok(PathTemplate(segs))
    }

    pub(crate) fn vars(&self) -> impl Iterator<Item = &str> {
        vars(&self.0)
    }

    pub(crate) fn fill(&self, values: &BTreeMap<String, String>) -> Result<String> {
        let mut out = String::new();
        for p in &self.0 {
            out.push('/');
            out.push_str(&fill_piece(p, values, ValueKind::Segment)?);
        }
        Ok(out)
    }
}

/// An `https://` URL with placeholders in its host and path, and a literal query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UrlTemplate {
    pub(crate) host: HostPattern,
    pub(crate) path: PathTemplate,
    query: Option<String>,
}

impl UrlTemplate {
    pub(crate) fn parse(s: &str) -> std::result::Result<Self, String> {
        let Some(rest) = s.strip_prefix("https://") else {
            return Err(format!("`{s}` must start with https://"));
        };
        if rest.contains('#') {
            return Err(format!("`{s}` must not have a fragment"));
        }
        let (before_query, query) = match rest.split_once('?') {
            Some((a, q)) => (a, Some(q.to_owned())),
            None => (rest, None),
        };
        if query
            .as_deref()
            .is_some_and(|q| q.contains('{') || q.contains('}'))
        {
            return Err(format!("`{s}`: placeholders are not allowed in the query"));
        }
        let (host, path) = match before_query.find('/') {
            Some(i) => before_query.split_at(i),
            None => (before_query, ""),
        };
        let t = UrlTemplate {
            host: HostPattern::parse(host)?,
            path: PathTemplate::parse(path)?,
            query,
        };
        // A template with no placeholders must already be a valid URL.
        if t.vars().next().is_none() {
            t.fill(&BTreeMap::new())
                .map_err(|e| format!("`{s}`: {e}"))?;
        }
        Ok(t)
    }

    /// A base URL: like [`UrlTemplate::parse`], but a trailing `/` is
    /// dropped (`https://api.notion.com/` is the host's root) and a query is
    /// refused, since a caller's path and query follow it.
    pub(crate) fn parse_base(s: &str) -> std::result::Result<Self, String> {
        let trimmed = s.strip_suffix('/').unwrap_or(s);
        let t = UrlTemplate::parse(trimmed)?;
        if t.query.is_some() {
            return Err(format!("`{s}`: a base URL has no query"));
        }
        Ok(t)
    }

    pub(crate) fn query(&self) -> Option<&str> {
        self.query.as_deref()
    }

    pub(crate) fn vars(&self) -> impl Iterator<Item = &str> {
        self.host.vars().chain(self.path.vars())
    }

    /// Fills the template and checks that the result has exactly the host
    /// that was meant: belt and braces on top of the value patterns.
    pub(crate) fn fill(&self, values: &BTreeMap<String, String>) -> Result<Url> {
        let host = self.host.fill(values)?;
        let mut s = format!("https://{host}{}", self.path.fill(values)?);
        if let Some(q) = &self.query {
            s.push('?');
            s.push_str(q);
        }
        let url = Url::parse(&s).map_err(|_| invalid("bad URL"))?;
        if url.host_str() != Some(host.as_str())
            || url.port().is_some()
            || !url.username().is_empty()
        {
            return Err(invalid("the URL left its host"));
        }
        Ok(url)
    }
}

/// Refuses caller paths that could climb out of a base path or confuse a URL
/// parser: dot segments (also percent-encoded), backslashes (also encoded),
/// fragments.
pub(crate) fn check_caller_path(p: &str) -> Result<()> {
    if !p.starts_with('/') || p.contains('\\') || p.contains('#') {
        return Err(invalid("bad path"));
    }
    let path = p.split('?').next().unwrap_or_default();
    if path.to_ascii_lowercase().contains("%5c") {
        return Err(invalid("bad path"));
    }
    for seg in path.split('/') {
        let s = seg.to_ascii_lowercase().replace("%2e", ".");
        if s == "." || s == ".." {
            return Err(invalid("dot segments are not allowed in a path"));
        }
    }
    Ok(())
}
