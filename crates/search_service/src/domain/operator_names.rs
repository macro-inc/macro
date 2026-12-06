//! Resolves the names typed into search operators to what the caller can
//! search: `tag:` to their tag options, `inbox:` to the inboxes they read,
//! `in:#` to the channels they are in, and a person's name after `from:`,
//! `assignee:` or `author:` to the people it names in their directory, and
//! `me` as an event's organizer to the organizers of the events the caller
//! made: their own inboxes' addresses, and the Google group calendars those
//! can write, whose events are theirs when they created them. A name after
//! `agent:` (or after `assignee:` naming no person) names the caller's agents
//! it names by handle or name.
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

/// An agent the caller can see, as `agent:` names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NamedAgent {
    /// Its principal, `bot|<uuid>`, as the Agent field stores it.
    pub id: String,
    /// Its display name.
    pub name: String,
    /// Its mention handle, without the `@`.
    pub handle: String,
}

/// The agents a viewer can see: their own, their teams', and those in
/// channels they are in. The app that mounts search provides it, as it
/// composes the bots service.
// Object-safe so `SearchHandlerState` can hold it without a type parameter.
#[async_trait::async_trait]
pub trait SearchAgentNames: Send + Sync + 'static {
    /// Every agent `viewer` can see.
    async fn agents(&self, viewer: MacroUserIdStr<'_>) -> Result<Vec<NamedAgent>, Report>;
}

/// Whether the lowercased `typed` names `agent`: its handle, with or without
/// the `@`, its whole name, or each typed word starts a word of its name.
pub(crate) fn names_agent(typed: &str, agent: &NamedAgent) -> bool {
    let typed = typed.trim();
    let handle = typed.strip_prefix('@').unwrap_or(typed);
    if handle.eq_ignore_ascii_case(&agent.handle) {
        return true;
    }
    let name = agent.name.to_lowercase();
    if name == typed {
        return true;
    }
    let words: Vec<&str> = name.split_whitespace().collect();
    let mut typed_words = typed.split_whitespace().peekable();
    typed_words.peek().is_some()
        && typed_words.all(|word| words.iter().any(|candidate| candidate.starts_with(word)))
}

/// An inbox the caller reads, with its address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InboxAddress {
    pub link_id: Uuid,
    pub address: String,
}

/// The organizers of the events the caller made.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct OwnOrganizers {
    /// The address of each of the caller's own inboxes.
    pub addresses: Vec<String>,
    /// The Google group calendars those inboxes can write. Google names one
    /// as the organizer of every event made on it, whoever made it, so such
    /// an event is the caller's only when one of `addresses` created it.
    pub group_calendars: Vec<String>,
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

    /// The organizers of the events the caller made: the address of each of
    /// their own inboxes and the Google group calendars those inboxes can
    /// write. A calendar whose id is a person's address is never theirs, and
    /// delegated inboxes are someone else's.
    fn own_organizers(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<OwnOrganizers, Report>> + Send;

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

    /// The agents the caller can see ([`SearchAgentNames`]).
    fn agents(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<NamedAgent>, Report>> + Send;
}

/// The names a search's operators typed.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct TypedNames {
    pub tags: Vec<String>,
    pub inboxes: Vec<String>,
    pub channels: Vec<String>,
    pub people: Vec<String>,
    /// Names of agents: after `agent:`, and the person names after
    /// `assignee:`, which name an agent when they name no person.
    pub agents: Vec<String>,
    /// `me` named an event's organizer: one of the caller's own inboxes, or a
    /// group calendar one can write for the events the caller made there.
    pub own_organizers: bool,
}

impl TypedNames {
    pub(crate) fn is_empty(&self) -> bool {
        self.tags.is_empty()
            && self.inboxes.is_empty()
            && self.channels.is_empty()
            && self.people.is_empty()
            && self.agents.is_empty()
            && !self.own_organizers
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
    agents: Vec<(String, Vec<String>)>,
    own_organizers: OwnOrganizers,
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

    /// The `bot|<uuid>` ids of the agents `name` names.
    pub(crate) fn agents(&self, name: &str) -> &[String] {
        ids_named(&self.agents, name)
    }

    /// The organizers of the events the caller made, lowercased and
    /// distinct, when the search asked for them.
    pub(crate) fn own_organizers(&self) -> &OwnOrganizers {
        &self.own_organizers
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
            agents: Vec::new(),
            own_organizers: OwnOrganizers::default(),
        }
    }

    /// These names with `agents` resolved too, lowercased.
    pub(crate) fn with_agents(self, agents: Vec<(String, Vec<String>)>) -> Self {
        Self { agents, ..self }
    }

    /// These names with `people` resolved too, lowercased.
    pub(crate) fn with_people(self, people: Vec<(String, Vec<String>)>) -> Self {
        Self { people, ..self }
    }

    /// These names with the organizers of the caller's events, lowercased.
    pub(crate) fn with_own_organizers(self, own_organizers: OwnOrganizers) -> Self {
        Self {
            own_organizers,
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
            search.agent_names = names.agents.len(),
            search.own_organizers = names.own_organizers,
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
        let agent_names = distinct(&names.agents);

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
        let inboxes = async {
            if inbox_names.is_empty() {
                return Ok(Vec::new());
            }
            let inboxes = self.0.inboxes(user).await?;
            Ok::<_, Report>(
                inbox_names
                    .iter()
                    .map(|address| {
                        let ids = inboxes
                            .iter()
                            .filter(|inbox| inbox.address.to_lowercase() == *address)
                            .map(|inbox| inbox.link_id)
                            .collect();
                        (address.clone(), ids)
                    })
                    .collect(),
            )
        };
        let own_organizers = async {
            if !names.own_organizers {
                return Ok(OwnOrganizers::default());
            }
            let own = self.0.own_organizers(user).await?;
            Ok::<_, Report>(OwnOrganizers {
                addresses: distinct(&own.addresses),
                group_calendars: distinct(&own.group_calendars),
            })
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

        // One read lists the caller's agents for every name.
        let agents = async {
            if agent_names.is_empty() {
                return Ok(Vec::new());
            }
            let agents = self.0.agents(user).await?;
            Ok::<_, Report>(
                agent_names
                    .iter()
                    .map(|name| {
                        let ids = agents
                            .iter()
                            .filter(|agent| names_agent(name, agent))
                            .map(|agent| agent.id.clone())
                            .collect();
                        (name.clone(), ids)
                    })
                    .collect(),
            )
        };

        let (tags, inboxes, own_organizers, channels, people, agents) =
            tokio::try_join!(tags, inboxes, own_organizers, channels, people, agents)?;
        Ok(NamedIds {
            tags,
            inboxes,
            channels,
            people,
            agents,
            own_organizers,
        })
    }
}
