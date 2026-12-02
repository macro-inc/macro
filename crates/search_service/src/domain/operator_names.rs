//! Resolves the names typed into search operators to what the caller can
//! search: `tag:` to their tag options, `inbox:` to the inboxes they read,
//! `in:#` to the channels they are in, and a person's name after `from:`,
//! `assignee:` or `author:` to the people it names in their directory, and
//! `me` as an event's organizer to the addresses of the caller's own inboxes.
//! Each read runs only when a search typed a name it resolves.

use std::future::Future;

use macro_user_id::{
    lowercased::Lowercase,
    user_id::{MacroUserId, MacroUserIdStr},
};
use rootcause::Report;
use uuid::Uuid;

use crate::domain::email_search::TagOption;

#[cfg(test)]
mod test;

/// Most channels one `in:#` name reaches; a name is rarely shared at all.
pub(crate) const MAX_CHANNELS_NAMED: usize = 20;

/// Most people one name reaches, best named first, as channel names are capped.
pub(crate) const MAX_PEOPLE_NAMED: usize = 20;

/// The people a typed name names in a viewer's directory, by the rule the
/// contact search's "named by" uses: their whole name, or for one word their
/// first name, equals it, or each typed word starts a word of their name.
/// The app that mounts search provides it, as it composes the directory.
// Object-safe so `SearchHandlerState` can hold it without a type parameter.
#[async_trait::async_trait]
pub trait SearchPeopleNames: Send + Sync + 'static {
    /// The lowercased user ids of at most `limit` people `name` names for
    /// `viewer`, exact names first. Text that names nobody (an address, a
    /// user id, no letter or digit) returns none.
    async fn people_named(
        &self,
        viewer: MacroUserIdStr<'_>,
        name: &str,
        limit: usize,
    ) -> Result<Vec<String>, Report>;
}

/// An inbox the caller reads, with its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InboxAddress {
    pub link_id: Uuid,
    pub address: String,
    /// The caller's own inbox, not one delegated to them.
    pub own: bool,
}

/// The reads behind [`OperatorNamesService`].
pub(crate) trait OperatorNameSource: Send + Sync {
    /// The tag options the caller can see.
    fn tag_options(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<TagOption>, Report>> + Send;

    /// The inboxes the caller reads: their own and those delegated to them.
    fn inboxes(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<InboxAddress>, Report>> + Send;

    /// At most `limit` channels the caller is in, other than DMs, whose name
    /// is `name` ignoring case.
    fn channels_named(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        name: &str,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<Uuid>, Report>> + Send;

    /// The lowercased user ids of at most `limit` people `name` names in
    /// the caller's directory ([`SearchPeopleNames`]).
    fn people_named(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        name: &str,
        limit: usize,
    ) -> impl Future<Output = Result<Vec<String>, Report>> + Send;
}

/// The names a search's operators typed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct TypedNames {
    pub tags: Vec<String>,
    pub inboxes: Vec<String>,
    pub channels: Vec<String>,
    pub people: Vec<String>,
    /// `me` named an event's organizer, who organizes from one of the
    /// caller's own inboxes.
    pub own_addresses: bool,
}

impl TypedNames {
    pub(crate) fn is_empty(&self) -> bool {
        self.tags.is_empty()
            && self.inboxes.is_empty()
            && self.channels.is_empty()
            && self.people.is_empty()
            && !self.own_addresses
    }
}

/// What each typed name reaches for the caller. A name that reaches nothing
/// has no ids.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct NamedIds {
    tags: Vec<(String, Vec<Uuid>)>,
    inboxes: Vec<(String, Vec<Uuid>)>,
    channels: Vec<(String, Vec<Uuid>)>,
    people: Vec<(String, Vec<String>)>,
    own_addresses: Vec<String>,
}

fn ids_named<'a, T>(named: &'a [(String, Vec<T>)], name: &str) -> &'a [T] {
    let name = name.to_lowercase();
    named
        .iter()
        .find(|(typed, _)| *typed == name)
        .map_or(&[], |(_, ids)| ids.as_slice())
}

impl NamedIds {
    /// The tag options named `name`.
    pub(crate) fn tag(&self, name: &str) -> &[Uuid] {
        ids_named(&self.tags, name)
    }

    /// The inbox whose address is `address`.
    pub(crate) fn inbox(&self, address: &str) -> &[Uuid] {
        ids_named(&self.inboxes, address)
    }

    /// The channels named `name`.
    pub(crate) fn channel(&self, name: &str) -> &[Uuid] {
        ids_named(&self.channels, name)
    }

    /// The lowercased user ids of the people `name` names.
    pub(crate) fn people(&self, name: &str) -> &[String] {
        ids_named(&self.people, name)
    }

    /// The lowercased addresses of the caller's own inboxes, when the search
    /// asked for them.
    pub(crate) fn own_addresses(&self) -> &[String] {
        &self.own_addresses
    }
}

#[cfg(test)]
impl NamedIds {
    /// Names as a lookup resolved them, lowercased.
    pub(crate) fn from_parts(
        tags: Vec<(String, Vec<Uuid>)>,
        inboxes: Vec<(String, Vec<Uuid>)>,
        channels: Vec<(String, Vec<Uuid>)>,
    ) -> Self {
        Self {
            tags,
            inboxes,
            channels,
            people: Vec::new(),
            own_addresses: Vec::new(),
        }
    }

    /// These names with `people` resolved too, lowercased.
    pub(crate) fn with_people(self, people: Vec<(String, Vec<String>)>) -> Self {
        Self { people, ..self }
    }

    /// These names with the caller's own inbox addresses, lowercased.
    pub(crate) fn with_own_addresses(self, own_addresses: Vec<String>) -> Self {
        Self {
            own_addresses,
            ..self
        }
    }
}

/// `label` as a typed value can hold it: a query's terms drop the phrase
/// quotes they're typed with, so a tag named `Q3 "Plan"` is typed as
/// `tag:"Q3 Plan"`, and a channel named `Launch "beta"` as
/// `in:#"Launch beta"`.
pub(crate) fn as_typed(label: &str) -> String {
    label
        .chars()
        .filter(|c| !matches!(c, '"' | '“' | '”' | '„'))
        .collect()
}

/// Distinct lowercased names, in the order typed.
fn distinct(names: &[String]) -> Vec<String> {
    let mut seen: Vec<String> = Vec::new();
    for name in names {
        let name = name.to_lowercase();
        if !seen.contains(&name) {
            seen.push(name);
        }
    }
    seen
}

/// Resolves typed names for one caller.
pub(crate) struct OperatorNamesService<S>(pub S);

impl<S: OperatorNameSource> OperatorNamesService<S> {
    /// Looks up every name in `names`, ignoring case, among what `user` can
    /// search.
    #[tracing::instrument(
        name = "search.resolve_operator_names",
        skip_all,
        fields(
            search.tag_names = names.tags.len(),
            search.inbox_names = names.inboxes.len(),
            search.channel_names = names.channels.len(),
            search.people_names = names.people.len(),
            search.own_addresses = names.own_addresses,
            search.people_names_failed = tracing::field::Empty,
        ),
        err
    )]
    pub(crate) async fn resolve(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        names: &TypedNames,
    ) -> Result<NamedIds, Report> {
        let tag_names = distinct(&names.tags);
        let inbox_names = distinct(&names.inboxes);
        let channel_names = distinct(&names.channels);
        let people_names = distinct(&names.people);

        let tags = async {
            if tag_names.is_empty() {
                return Ok(Vec::new());
            }
            let options = self.0.tag_options(user).await?;
            Ok::<_, Report>(
                tag_names
                    .iter()
                    .map(|name| {
                        let ids = options
                            .iter()
                            .filter(|option| as_typed(&option.label).to_lowercase() == *name)
                            .map(|option| option.option_id)
                            .collect();
                        (name.clone(), ids)
                    })
                    .collect(),
            )
        };
        // `inbox:` and an organizer `me` read the caller's inboxes once.
        let inboxes = async {
            if inbox_names.is_empty() && !names.own_addresses {
                return Ok((Vec::new(), Vec::new()));
            }
            let inboxes = self.0.inboxes(user).await?;
            let named = inbox_names
                .iter()
                .map(|address| {
                    let ids = inboxes
                        .iter()
                        .filter(|inbox| inbox.address.to_lowercase() == *address)
                        .map(|inbox| inbox.link_id)
                        .collect();
                    (address.clone(), ids)
                })
                .collect();
            let own_addresses = if names.own_addresses {
                let own: Vec<String> = inboxes
                    .iter()
                    .filter(|inbox| inbox.own)
                    .map(|inbox| inbox.address.to_lowercase())
                    .collect();
                distinct(&own)
            } else {
                Vec::new()
            };
            Ok::<_, Report>((named, own_addresses))
        };
        let channels = async {
            let mut named = Vec::with_capacity(channel_names.len());
            for name in &channel_names {
                let ids = self
                    .0
                    .channels_named(user, name, MAX_CHANNELS_NAMED)
                    .await?;
                named.push((name.clone(), ids));
            }
            Ok::<_, Report>(named)
        };

        // Each name reads the whole directory, so they run side by side; the
        // search caps how many it sends. A name whose read fails names nobody,
        // as one naming no one does, rather than failing the search.
        let people = async {
            let answers = futures::future::join_all(people_names.iter().map(|name| async move {
                let ids = self.0.people_named(user, name, MAX_PEOPLE_NAMED).await;
                (name.clone(), ids)
            }))
            .await;
            let mut failed = 0_usize;
            let named = answers
                .into_iter()
                .map(|(name, ids)| {
                    let ids = ids.unwrap_or_else(|error| {
                        failed += 1;
                        tracing::warn!(error = ?error, "a person's name could not be read");
                        Vec::new()
                    });
                    (name, ids)
                })
                .collect::<Vec<_>>();
            tracing::Span::current().record("search.people_names_failed", failed);
            Ok::<_, Report>(named)
        };

        let (tags, (inboxes, own_addresses), channels, people) =
            tokio::try_join!(tags, inboxes, channels, people)?;
        Ok(NamedIds {
            tags,
            inboxes,
            channels,
            people,
            own_addresses,
        })
    }
}
