//! A provider's proxy list: one `host:port:username:password` per line (the
//! password is the rest of the line), blank lines and `#` comments skipped.

use chrono::{DateTime, Utc};
use nom::{
    IResult, Parser,
    bytes::complete::take_till1,
    character::complete::{char, u16 as port},
    combinator::{all_consuming, rest, verify},
};

use super::{ImportedProxy, ProxyCredentials};
use crate::domain::browser_network::{ProxyCountry, ProxyScheme, ProxySecret};

/// A line of the list that isn't `host:port:username:password`. Names the
/// line, never its text: it holds a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("line {line} of the proxy list is not host:port:username:password")]
pub struct ProxyListError {
    /// The line, from 1.
    pub line: usize,
}

type Fields<'a> = (&'a str, u16, &'a str, &'a str);

fn line(input: &str) -> IResult<&str, Fields<'_>> {
    let field = || take_till1(|c: char| c == ':');
    let (input, (host, _, port, _, username, _, password)) = (
        field(),
        char(':'),
        verify(port, |port: &u16| *port != 0),
        char(':'),
        field(),
        char(':'),
        verify(rest, |password: &str| !password.is_empty()),
    )
        .parse(input)?;
    Ok((input, (host, port, username, password)))
}

/// The proxies in `list`, all in `country`, spoken to over `scheme`, served
/// until `expires_at` if the provider said.
pub fn parse_proxy_list(
    list: &str,
    country: ProxyCountry,
    scheme: ProxyScheme,
    expires_at: Option<DateTime<Utc>>,
) -> Result<Vec<ImportedProxy>, ProxyListError> {
    let mut proxies = Vec::new();
    for (index, text) in list.lines().enumerate() {
        let text = text.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let (_, (host, port, username, password)) = all_consuming(line)
            .parse(text)
            .map_err(|_| ProxyListError { line: index + 1 })?;
        proxies.push(ImportedProxy {
            scheme,
            host: host.to_owned(),
            port,
            country,
            credentials: ProxyCredentials {
                username: ProxySecret::new(username.to_owned()),
                password: ProxySecret::new(password.to_owned()),
            },
            expires_at,
        });
    }
    Ok(proxies)
}
