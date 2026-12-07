//! `WWW-Authenticate` challenges (RFC 9110 section 11.6.1), as an MCP server
//! or its probe sends them: `Bearer resource_metadata="…", scope="…"`.

use std::collections::BTreeMap;

use nom::branch::alt;
use nom::bytes::complete::{escaped_transform, is_not, take_while, take_while1};
use nom::character::complete::{anychar, char, space0};
use nom::combinator::opt;
use nom::sequence::{delimited, preceded};
use nom::{IResult, Parser};

use crate::model::Scope;

/// One challenge. Scheme and parameter names are lowercased.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Challenge {
    pub(crate) scheme: String,
    pub(crate) params: BTreeMap<String, String>,
}

impl Challenge {
    /// The space-separated `scope` parameter.
    pub(crate) fn scopes(&self) -> Vec<Scope> {
        self.params
            .get("scope")
            .map(|s| split_scopes(s))
            .unwrap_or_default()
    }

    pub(crate) fn param(&self, name: &str) -> Option<&str> {
        self.params.get(name).map(String::as_str)
    }
}

pub(crate) fn split_scopes(s: &str) -> Vec<Scope> {
    s.split_whitespace().map(|x| Scope(x.to_owned())).collect()
}

/// The first `Bearer` challenge in `headers`.
pub(crate) fn bearer(headers: &http::HeaderMap) -> Option<Challenge> {
    challenges(headers)
        .into_iter()
        .find(|c| c.scheme == "bearer")
}

/// Every challenge in every `WWW-Authenticate` header, in order. Parsing a
/// header stops at the first thing that isn't a challenge or a parameter.
pub(crate) fn challenges(headers: &http::HeaderMap) -> Vec<Challenge> {
    let mut out: Vec<Challenge> = Vec::new();
    for value in headers.get_all(http::header::WWW_AUTHENTICATE) {
        let Ok(value) = value.to_str() else { continue };
        parse_header(value, &mut out);
    }
    out
}

/// A header is a list of items: a bare token starts a challenge, a
/// `name=value` item is a parameter of the challenge before it.
fn parse_header(mut rest: &str, out: &mut Vec<Challenge>) {
    let mut in_header = false;
    loop {
        let (after_separator, _) = separator(rest).unwrap_or((rest, rest));
        if after_separator.is_empty() {
            return;
        }
        let Ok((after_item, (name, value))) = item(after_separator) else {
            return;
        };
        let name = name.to_ascii_lowercase();
        match (value, out.last_mut()) {
            (Some(value), Some(current)) if in_header => {
                current.params.insert(name, value);
            }
            // A parameter before any scheme: not a challenge.
            (Some(_), _) => return,
            (None, _) => {
                out.push(Challenge {
                    scheme: name,
                    params: BTreeMap::new(),
                });
                in_header = true;
            }
        }
        rest = after_item;
    }
}

fn separator(i: &str) -> IResult<&str, &str> {
    take_while(|c| c == ' ' || c == '\t' || c == ',').parse(i)
}

/// RFC 9110 token characters, plus `/` and `:` so an unquoted URL value
/// still parses.
fn is_token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || "!#$%&'*+-.^_`|~/:".contains(c)
}

fn token(i: &str) -> IResult<&str, &str> {
    take_while1(is_token_char).parse(i)
}

fn quoted(i: &str) -> IResult<&str, String> {
    delimited(
        char('"'),
        opt(escaped_transform(is_not("\\\""), '\\', anychar)).map(Option::unwrap_or_default),
        char('"'),
    )
    .parse(i)
}

/// `token`, optionally followed by `= value`.
fn item(i: &str) -> IResult<&str, (&str, Option<String>)> {
    let value = alt((quoted, token.map(str::to_owned)));
    (token, opt(preceded((space0, char('='), space0), value))).parse(i)
}

#[cfg(test)]
mod test;
