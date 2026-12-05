//! The address shown and copied beside an account's name.
//!
//! A person's is the email their id carries. An agent teammate's account is
//! made with a placeholder under the reserved `.invalid` domain, which nobody
//! can mail, so its address is its mailbox's, read from agent_mailbox, and it
//! has none until that mailbox is ready. A placeholder is never shown.

use std::collections::HashMap;

use agent_mailbox_core::ports::MailboxAddresses;
use macro_user_id::cowlike::CowLike;
use macro_user_id::email::ReadEmailParts;
use macro_user_id::user_id::{MacroUserId, MacroUserIdStr};
use shared_types::user::UserName;

#[cfg(test)]
mod test;

/// Reads the address to show for each account.
pub struct ShownEmails<Addresses> {
    addresses: Addresses,
}

impl<Addresses: MailboxAddresses> ShownEmails<Addresses> {
    /// Read agent teammates' addresses from `addresses`.
    pub fn new(addresses: Addresses) -> Self {
        Self { addresses }
    }

    /// Set each name's `email` to the address to show for its account.
    pub async fn fill(&self, names: &mut [UserName]) {
        let ids: Vec<&str> = names.iter().map(|name| name.id.as_str()).collect();
        let emails = self.emails(&ids).await;
        for (name, email) in names.iter_mut().zip(emails) {
            name.email = email;
        }
    }

    /// The address to show for each of `ids`, in order: `None` for an id that
    /// is not an account id, and for an agent teammate without a ready
    /// mailbox.
    #[tracing::instrument(
        name = "user.shown_emails",
        skip_all,
        fields(account_count = ids.len(), agent_count = tracing::field::Empty)
    )]
    pub async fn emails(&self, ids: &[&str]) -> Vec<Option<String>> {
        let accounts: Vec<Option<Account>> = ids.iter().map(|id| Account::parse(id)).collect();

        let agents: Vec<MacroUserIdStr<'static>> = accounts
            .iter()
            .flatten()
            .filter_map(|account| match account {
                Account::Person(_) => None,
                Account::Agent(agent) => Some(agent.clone()),
            })
            .collect();
        tracing::Span::current().record("agent_count", agents.len());

        let addresses = self.addresses_of(&agents).await;

        accounts
            .into_iter()
            .map(|account| match account? {
                Account::Person(email) => Some(email),
                Account::Agent(agent) => addresses.get(&agent).cloned(),
            })
            .collect()
    }

    /// The agents' mailbox addresses, by agent. A failed read shows no
    /// agent's address rather than failing the names around it.
    async fn addresses_of(
        &self,
        agents: &[MacroUserIdStr<'static>],
    ) -> HashMap<MacroUserIdStr<'static>, String> {
        if agents.is_empty() {
            return HashMap::new();
        }

        match self.addresses.ready_addresses(agents).await {
            Ok(addresses) => addresses
                .into_iter()
                .map(|mailbox| (mailbox.agent, mailbox.address))
                .collect(),
            Err(error) => {
                tracing::warn!(error = %error, "agent mailbox addresses unavailable");
                HashMap::new()
            }
        }
    }
}

/// An account, as its id says.
enum Account {
    /// An account with a real email: shown as is.
    Person(String),
    /// An agent teammate's account, made with a placeholder address.
    Agent(MacroUserIdStr<'static>),
}

impl Account {
    /// The account `id` names, or `None` when it is not a `macro|` id.
    fn parse(id: &str) -> Option<Self> {
        let parsed = MacroUserId::parse_from_str(id).ok()?;
        let domain = parsed.email_part().domain_part().to_owned();
        let is_placeholder = domain
            .rsplit('.')
            .next()
            .is_some_and(|top_level| top_level.eq_ignore_ascii_case("invalid"));

        if !is_placeholder {
            return Some(Self::Person(parsed.email_str().to_owned()));
        }

        let agent = MacroUserIdStr::parse_from_str(id).ok()?.into_owned();
        Some(Self::Agent(agent))
    }
}
