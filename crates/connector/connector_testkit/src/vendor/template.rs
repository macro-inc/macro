//! URL templates from definitions (`https://{shop}.myshopify.com/admin/...`),
//! matched against requests and filled per account, and JSON pointers written
//! into the vendor's answers.

use std::collections::BTreeMap;

use serde_json::{Map, Value};
use url::Url;

/// Values captured from, or filled into, `{placeholders}`.
pub(super) type Vars = BTreeMap<String, String>;

/// One DNS label or path segment: literal, or a whole `{placeholder}`.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    Lit(String),
    Var(String),
}

fn piece(s: &str) -> Result<Piece, String> {
    if let Some(inner) = s.strip_prefix('{').and_then(|r| r.strip_suffix('}')) {
        if inner.is_empty()
            || !inner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
        {
            return Err(format!("bad placeholder `{s}`"));
        }
        return Ok(Piece::Var(inner.to_owned()));
    }
    if s.contains(['{', '}']) {
        return Err(format!(
            "a placeholder must fill a whole label or segment: `{s}`"
        ));
    }
    Ok(Piece::Lit(s.to_owned()))
}

fn match_pieces(pieces: &[Piece], parts: &[&str], vars: &mut Vars) -> bool {
    if pieces.len() != parts.len() {
        return false;
    }
    for (p, part) in pieces.iter().zip(parts) {
        match p {
            Piece::Lit(l) if l == part => {}
            Piece::Lit(_) => return false,
            Piece::Var(_) if part.is_empty() => return false,
            Piece::Var(name) => match vars.get(name) {
                Some(seen) if seen != part => return false,
                Some(_) => {}
                None => {
                    vars.insert(name.clone(), (*part).to_owned());
                }
            },
        }
    }
    true
}

fn fill_pieces(pieces: &[Piece], vars: &Vars) -> Option<Vec<String>> {
    pieces
        .iter()
        .map(|p| match p {
            Piece::Lit(l) => Some(l.clone()),
            Piece::Var(n) => vars.get(n).cloned(),
        })
        .collect()
}

fn piece_vars(pieces: &[Piece]) -> impl Iterator<Item = &str> {
    pieces.iter().filter_map(|p| match p {
        Piece::Var(n) => Some(n.as_str()),
        Piece::Lit(_) => None,
    })
}

/// A host such as `{shop}.myshopify.com`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct HostPattern(Vec<Piece>);

impl HostPattern {
    pub(super) fn parse(s: &str) -> Result<Self, String> {
        if s.is_empty() || s.contains(['/', ':', '@', '?', '#', ' ']) {
            return Err(format!("`{s}` is not a host name"));
        }
        let pieces = s
            .split('.')
            .map(|l| {
                piece(l).map(|p| match p {
                    Piece::Lit(l) => Piece::Lit(l.to_ascii_lowercase()),
                    var => var,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        if pieces
            .iter()
            .any(|p| matches!(p, Piece::Lit(l) if l.is_empty()))
        {
            return Err(format!("`{s}` has an empty label"));
        }
        Ok(HostPattern(pieces))
    }

    /// Whether `host` fits, capturing placeholder values into `vars`.
    pub(super) fn matches(&self, host: &str, vars: &mut Vars) -> bool {
        let parts: Vec<&str> = host.split('.').collect();
        match_pieces(&self.0, &parts, vars)
    }

    pub(super) fn fill(&self, vars: &Vars) -> Option<String> {
        fill_pieces(&self.0, vars).map(|labels| labels.join("."))
    }

    pub(super) fn vars(&self) -> impl Iterator<Item = &str> {
        piece_vars(&self.0)
    }
}

/// The segments of a URL path: `/a/b` is `["a", "b"]`, `/` is `[""]`, and
/// the empty string (a definition's default base path) is `[]`.
fn segments(path: &str) -> Vec<&str> {
    match path.strip_prefix('/') {
        Some(rest) => rest.split('/').collect(),
        None if path.is_empty() => Vec::new(),
        None => vec![path],
    }
}

/// A path such as `/app/installations/{installation_id}/access_tokens`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct PathPattern(Vec<Piece>);

impl PathPattern {
    /// A whole path (`/v1/oauth/token`).
    pub(super) fn parse(s: &str) -> Result<Self, String> {
        if !s.is_empty() && !s.starts_with('/') {
            return Err(format!("`{s}` must start with /"));
        }
        let pieces = segments(s)
            .into_iter()
            .map(piece)
            .collect::<Result<Vec<_>, _>>()?;
        Ok(PathPattern(pieces))
    }

    /// How many segments the path has (a base path's length).
    pub(super) fn depth(&self) -> usize {
        self.0.len()
    }

    /// Whether `path` is exactly this, capturing placeholder values.
    pub(super) fn matches(&self, path: &str, vars: &mut Vars) -> bool {
        match_pieces(&self.0, &segments(path), vars)
    }

    /// The rest of `path` after this base (always starting with `/`), if
    /// `path` continues it.
    pub(super) fn strip_prefix(&self, path: &str, vars: &mut Vars) -> Option<String> {
        let segs = segments(path);
        let n = self.0.len();
        if segs.len() < n || !match_pieces(&self.0, &segs[..n], vars) {
            return None;
        }
        Some(format!("/{}", segs[n..].join("/")))
    }

    #[cfg(test)]
    pub(super) fn fill(&self, vars: &Vars) -> Option<String> {
        let segs = fill_pieces(&self.0, vars)?;
        Some(if segs.is_empty() {
            String::new()
        } else {
            format!("/{}", segs.join("/"))
        })
    }

    pub(super) fn vars(&self) -> impl Iterator<Item = &str> {
        piece_vars(&self.0)
    }
}

/// An absolute `https` URL template: host, path, and the query it always carries.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct UrlPattern {
    pub(super) host: HostPattern,
    pub(super) path: PathPattern,
    pub(super) query: Vec<(String, String)>,
}

impl UrlPattern {
    pub(super) fn parse(s: &str) -> Result<Self, String> {
        let rest = s
            .strip_prefix("https://")
            .ok_or_else(|| format!("`{s}` is not an https URL"))?;
        if rest.contains('#') {
            return Err(format!("`{s}` has a fragment"));
        }
        let (before_query, query) = rest.split_once('?').unwrap_or((rest, ""));
        let (host, path) = match before_query.find('/') {
            Some(i) => before_query.split_at(i),
            None => (before_query, "/"),
        };
        Ok(UrlPattern {
            host: HostPattern::parse(host)?,
            path: PathPattern::parse(path)?,
            query: url::form_urlencoded::parse(query.as_bytes())
                .into_owned()
                .collect(),
        })
    }

    /// A base URL (`https://{shop}.myshopify.com/admin/api/2025-10`): its
    /// host, and the path every path-only request continues, without a
    /// trailing slash (`https://api.notion.com` has an empty one). No query.
    pub(super) fn parse_base(s: &str) -> Result<Self, String> {
        let mut base = UrlPattern::parse(s)?;
        if !base.query.is_empty() {
            return Err(format!("`{s}` has a query"));
        }
        while base.path.0.last() == Some(&Piece::Lit(String::new())) {
            base.path.0.pop();
        }
        Ok(base)
    }

    /// The placeholder values if `url` is this endpoint (scheme, host and
    /// path; the query is the caller's to check).
    pub(super) fn matches(&self, url: &Url) -> Option<Vars> {
        if url.scheme() != "https" || url.port().is_some() {
            return None;
        }
        let mut vars = Vars::new();
        (self.host.matches(url.host_str()?, &mut vars) && self.path.matches(url.path(), &mut vars))
            .then_some(vars)
    }

    /// The URL with placeholders filled from `vars`, query included.
    #[cfg(test)]
    pub(super) fn fill(&self, vars: &Vars) -> Option<Url> {
        let mut url = Url::parse(&format!(
            "https://{}{}",
            self.host.fill(vars)?,
            self.path.fill(vars)?
        ))
        .ok()?;
        if !self.query.is_empty() {
            url.query_pairs_mut().extend_pairs(&self.query);
        }
        Some(url)
    }

    pub(super) fn vars(&self) -> impl Iterator<Item = &str> {
        self.host.vars().chain(self.path.vars())
    }
}

fn unescape(token: &str) -> String {
    token.replace("~1", "/").replace("~0", "~")
}

/// Writes `value` at the JSON pointer `pointer` (RFC 6901), creating objects
/// (or arrays, before a numeric token) on the way.
pub(super) fn set_pointer(root: &mut Value, pointer: &str, value: Value) {
    let Some(rest) = pointer.strip_prefix('/') else {
        *root = value;
        return;
    };
    let tokens: Vec<String> = rest.split('/').map(unescape).collect();
    let mut cur = root;
    for (i, token) in tokens.iter().enumerate() {
        let slot = slot(cur, token);
        match tokens.get(i + 1) {
            None => {
                *slot = value;
                return;
            }
            Some(next) => {
                if !(slot.is_object() || slot.is_array()) {
                    *slot = if next.parse::<usize>().is_ok() {
                        Value::Array(Vec::new())
                    } else {
                        Value::Object(Map::new())
                    };
                }
                cur = slot;
            }
        }
    }
}

/// The child of `cur` named `token`, made if missing.
fn slot<'a>(cur: &'a mut Value, token: &str) -> &'a mut Value {
    let index = if cur.is_array() {
        token.parse::<usize>().ok()
    } else {
        None
    };
    match (cur, index) {
        (Value::Array(items), Some(i)) => {
            if items.len() <= i {
                items.resize(i + 1, Value::Null);
            }
            &mut items[i]
        }
        (other, _) => {
            if !other.is_object() {
                *other = Value::Object(Map::new());
            }
            let Value::Object(map) = other else {
                unreachable!("just made an object")
            };
            map.entry(token.to_owned()).or_insert(Value::Null)
        }
    }
}

#[cfg(test)]
mod test;
