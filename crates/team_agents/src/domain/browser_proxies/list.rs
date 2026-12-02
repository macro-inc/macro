//! A provider's proxy list: one `host:port:username:password` per line (the
//! password is the rest of the line), blank lines and `#` comments skipped.
//! Hosts are lowercased, so one endpoint is one proxy however it is spelled.

use chrono::{DateTime, Utc};
use nom::{
    IResult, Parser,
    bytes::complete::take_till1,
    character::complete::{char, u16 as port},
    combinator::{all_consuming, rest, verify},
};

use super::{ImportedProxy, ProxyCredentials};
use crate::domain::browser_network::{ProxyCountry, ProxyScheme, ProxySecret};

/// What is wrong with a list. Names lines, never their text: it holds
/// passwords.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ProxyListError {
    /// A line that isn't `host:port:username:password`.
    #[error("line {line} of the proxy list is not host:port:username:password")]
    Malformed {
        /// The line, from 1.
        line: usize,
    },
    /// Two lines name one `host:port` with different sign-ins.
    #[error("lines {first} and {second} of the proxy list give one host:port different sign-ins")]
    Conflicting {
        /// The earlier line, from 1.
        first: usize,
        /// The later line, from 1.
        second: usize,
    },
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
    // Each proxy with the line it came from; a repeat with the same sign-in
    // is dropped.
    let mut proxies: Vec<(usize, ImportedProxy)> = Vec::new();
    for (index, text) in list.lines().enumerate() {
        let line_number = index + 1;
        let text = text.trim();
        if text.is_empty() || text.starts_with('#') {
            continue;
        }
        let (_, (host, port, username, password)) = all_consuming(line)
            .parse(text)
            .map_err(|_| ProxyListError::Malformed { line: line_number })?;
        let proxy = ImportedProxy {
            scheme,
            host: host.trim().to_lowercase(),
            port,
            country,
            credentials: ProxyCredentials {
                username: ProxySecret::new(username.to_owned()),
                password: ProxySecret::new(password.to_owned()),
            },
            expires_at,
        };

        let earlier = proxies
            .iter()
            .find(|(_, seen)| seen.host == proxy.host && seen.port == proxy.port);
        match earlier {
            Some((_, seen)) if seen.credentials == proxy.credentials => {}
            Some((first, _)) => {
                return Err(ProxyListError::Conflicting {
                    first: *first,
                    second: line_number,
                });
            }
            None => proxies.push((line_number, proxy)),
        }
    }
    Ok(proxies.into_iter().map(|(_, proxy)| proxy).collect())
}
