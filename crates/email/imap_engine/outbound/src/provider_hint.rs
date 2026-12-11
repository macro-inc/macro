//! Passive provider classification uses catalog entries and domain-only DNS.

use hickory_resolver::{TokioResolver, proto::rr::RData};
use imap_engine_core::{
    discovery,
    models::{Discovery, Error},
};
use macro_user_id::{cowlike::ArcCowStr, email::Email};
use std::{sync::OnceLock, time::Duration};
use tokio::{sync::Semaphore, time::timeout};

const MX_LIMIT: usize = 32;
const DNS_BUDGET: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, strum::AsRefStr)]
#[strum(serialize_all = "snake_case")]
enum HintOutcome {
    Hit,
    Miss,
    Timeout,
    Ambiguous,
    Unavailable,
    Busy,
    Invalid,
}

/// Bounded passive lookup, deliberately without an HTTP/autoconfig client.
pub struct ProviderHints {
    resolver: OnceLock<TokioResolver>,
    slots: Semaphore,
}

impl Default for ProviderHints {
    fn default() -> Self {
        Self {
            resolver: OnceLock::new(),
            slots: Semaphore::new(32),
        }
    }
}

impl ProviderHints {
    /// Disclose only the validated domain in DNS, never an address or credentials.
    #[tracing::instrument(skip_all, name = "imap.provider_hint", fields(discovery.outcome = tracing::field::Empty))]
    pub async fn lookup(&self, email: &Email<ArcCowStr<'_>>) -> Result<Discovery, Error> {
        let (result, outcome) = self.lookup_inner(email).await;
        tracing::Span::current().record("discovery.outcome", outcome.as_ref());
        result
    }

    async fn lookup_inner(
        &self,
        email: &Email<ArcCowStr<'_>>,
    ) -> (Result<Discovery, Error>, HintOutcome) {
        let direct = match discovery::discover(email) {
            Ok(direct) => direct,
            Err(error) => return (Err(error), HintOutcome::Invalid),
        };
        if direct.provider.is_some() {
            return (Ok(direct), HintOutcome::Hit);
        }
        let domain = match discovery::address_domain(email) {
            Ok(domain) => domain,
            Err(error) => return (Err(error), HintOutcome::Invalid),
        };
        if discovery::is_reserved_domain(&domain) {
            return (Ok(direct), HintOutcome::Miss);
        }
        let Ok(_slot) = self.slots.try_acquire() else {
            return (Err(Error::Throttled), HintOutcome::Busy);
        };
        if self.resolver.get().is_none() {
            let Some(resolver) = TokioResolver::builder_tokio()
                .ok()
                .and_then(|b| b.build().ok())
            else {
                return (Err(Error::DnsUnavailable), HintOutcome::Unavailable);
            };
            let _ = self.resolver.set(resolver);
        }
        let Some(resolver) = self.resolver.get() else {
            return (Err(Error::DnsUnavailable), HintOutcome::Unavailable);
        };
        let answer = match timeout(DNS_BUDGET, resolver.mx_lookup(format!("{domain}."))).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => return (Err(Error::DnsUnavailable), HintOutcome::Unavailable),
            Err(_) => return (Err(Error::ConnectionTimedOut), HintOutcome::Timeout),
        };
        let records = answer
            .answers()
            .iter()
            .filter_map(|record| {
                if let RData::MX(mx) = &record.data {
                    Some((mx.preference, mx.exchange.to_ascii()))
                } else {
                    None
                }
            })
            .take(MX_LIMIT + 1)
            .collect::<Vec<_>>();
        let (discovery, outcome) = classify_mx(email, &records);
        let result = match outcome {
            HintOutcome::Hit | HintOutcome::Miss => Ok(discovery),
            HintOutcome::Ambiguous | HintOutcome::Unavailable => Err(Error::DnsUnavailable),
            HintOutcome::Timeout => Err(Error::ConnectionTimedOut),
            HintOutcome::Busy => Err(Error::Throttled),
            HintOutcome::Invalid => Err(Error::Invalid),
        };
        (result, outcome)
    }
}

fn classify_mx(
    email: &Email<ArcCowStr<'_>>,
    records: &[(u16, String)],
) -> (Discovery, HintOutcome) {
    if records.len() > MX_LIMIT {
        return (discovery::manual(), HintOutcome::Ambiguous);
    }
    let Some(priority) = records.iter().map(|(priority, _)| *priority).min() else {
        return (discovery::manual(), HintOutcome::Unavailable);
    };
    let mut hint: Option<Discovery> = None;
    let mut unknown = false;
    for (_, exchange) in records.iter().filter(|(p, _)| *p == priority) {
        let host = exchange.trim_end_matches('.');
        if host.is_empty() || !discovery::valid_host(host) {
            return (discovery::manual(), HintOutcome::Unavailable);
        }
        match discovery::from_mx(email, exchange).ok().flatten() {
            Some(found) => {
                if unknown
                    || hint
                        .as_ref()
                        .is_some_and(|previous| previous.provider != found.provider)
                {
                    return (discovery::manual(), HintOutcome::Ambiguous);
                }
                hint = Some(found);
            }
            None => {
                if hint.is_some() {
                    return (discovery::manual(), HintOutcome::Ambiguous);
                }
                unknown = true;
            }
        }
    }
    match hint {
        Some(hint) => (hint, HintOutcome::Hit),
        None => (discovery::manual(), HintOutcome::Miss),
    }
}

#[cfg(test)]
mod test;

#[async_trait::async_trait]
impl imap_engine_core::inbound_ports::ImapProviderHints for ProviderHints {
    async fn lookup(&self, email: &Email<ArcCowStr<'_>>) -> Result<Discovery, Error> {
        ProviderHints::lookup(self, email).await
    }
}
