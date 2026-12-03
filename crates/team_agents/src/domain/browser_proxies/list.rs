//! A provider's proxy list: one `host:port:username:password` per line (the
//! password is the rest of the line), blank lines and `#` comments skipped.
//! Hosts are normalized ([`Host`]), so one endpoint is one proxy however it
//! is spelled.

use std::num::NonZeroU16;
use std::str::FromStr;

use chrono::{DateTime, NaiveDate, Utc};
use nom::{
    IResult, Parser,
    bytes::complete::take_till1,
    character::complete::{char, u16 as port_number},
    combinator::{all_consuming, map_opt, map_res, rest, verify},
};

use super::{ImportedProxy, ProxyCredentials};
use crate::domain::browser_network::{Host, ProxyCountry, ProxyScheme, ProxySecret};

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

/// A line that isn't `host:port:username:password`. Says nothing of the
/// line: it holds a password.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("not host:port:username:password")]
pub struct MalformedProxyLine;

/// One line of a list: `host:port:username:password`, the password being the
/// rest of the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProxyLine {
    /// The proxy's host.
    pub host: Host,
    /// The proxy's port.
    pub port: NonZeroU16,
    /// The username.
    pub username: ProxySecret,
    /// The password.
    pub password: ProxySecret,
}

fn proxy_line(input: &str) -> IResult<&str, ProxyLine> {
    let field = || take_till1(|c: char| c == ':');
    let (input, (host, _, port, _, username, _, password)) = (
        map_res(field(), |host: &str| host.trim().parse::<Host>()),
        char(':'),
        map_opt(port_number, NonZeroU16::new),
        char(':'),
        field(),
        char(':'),
        verify(rest, |password: &str| !password.is_empty()),
    )
        .parse(input)?;
    let line = ProxyLine {
        host,
        port,
        username: ProxySecret::new(username.to_owned()),
        password: ProxySecret::new(password.to_owned()),
    };
    Ok((input, line))
}

impl FromStr for ProxyLine {
    type Err = MalformedProxyLine;

    fn from_str(line: &str) -> Result<Self, Self::Err> {
        all_consuming(proxy_line)
            .parse(line)
            .map(|(_, line)| line)
            .map_err(|_| MalformedProxyLine)
    }
}

/// When proxies the provider serves through `last_day` (UTC) lapse: the
/// first instant after it. `None` past the end of time.
pub fn lapses_after(last_day: NaiveDate) -> Option<DateTime<Utc>> {
    last_day
        .succ_opt()
        .and_then(|day| day.and_hms_opt(0, 0, 0))
        .map(|instant| instant.and_utc())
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
        let line: ProxyLine = text
            .parse()
            .map_err(|_| ProxyListError::Malformed { line: line_number })?;
        let proxy = ImportedProxy {
            scheme,
            host: line.host,
            port: line.port,
            country,
            credentials: ProxyCredentials {
                username: line.username,
                password: line.password,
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
