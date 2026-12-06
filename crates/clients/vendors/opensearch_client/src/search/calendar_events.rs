use crate::{
    Result, delegate_methods,
    error::OpensearchClientError,
    search::{
        builder::{SearchQueryBuilder, SearchQueryConfig},
        properties::build_tag_filter,
        query::{CreateQueryParams, MIN_PREFIX_LEN, QueryKey, create_query},
    },
};

use opensearch_query_builder::{BoolQueryBuilder, QueryType};
use opensearch_types::OpenSearchEntityType;

#[derive(Clone)]
pub(crate) struct CalendarEventSearchConfig;

impl SearchQueryConfig for CalendarEventSearchConfig {
    const USER_ID_KEY: Option<&'static str> = Some("owner_id");
    const TITLE_KEY: &'static str = "name";
    const ENTITY_INDEX: OpenSearchEntityType = OpenSearchEntityType::CalendarEvents;
}

/// Index field holding the title of every provider copy of the event.
const SOURCE_NAMES_KEY: &str = "source_names";

/// Index field holding the event's organizer, lowercased.
pub(crate) const ORGANIZER_KEY: &str = "organizer_email";

/// Index field holding who made the event, lowercased.
const CREATOR_KEY: &str = "creator_email";

/// Index field holding the attendees' addresses, lowercased.
pub(crate) const ATTENDEES_KEY: &str = "attendee_emails";

/// Index field holding every name the organizer goes by.
pub(crate) const ORGANIZER_NAMES_KEY: &str = "organizer_names";

/// Index field holding every name an attendee goes by.
pub(crate) const ATTENDEE_NAMES_KEY: &str = "attendee_names";

/// The fields a typed term matches as a title does: the event's titles and
/// the names of the people on it.
const TERM_TEXT_FIELDS: [&str; 4] = [
    CalendarEventSearchConfig::TITLE_KEY,
    SOURCE_NAMES_KEY,
    ORGANIZER_NAMES_KEY,
    ATTENDEE_NAMES_KEY,
];

/// The addresses a typed term matches from their start
/// ([`address_query`]).
const TERM_ADDRESS_FIELDS: [&str; 2] = [ORGANIZER_KEY, ATTENDEES_KEY];

pub use opensearch_types::search::calendar_events::OrganizerCalendars;

fn lowercased(addresses: Vec<String>) -> Vec<String> {
    addresses
        .into_iter()
        .map(|address| address.to_lowercase())
        .collect()
}

/// Query builder for the flat calendar events index.
///
/// One doc per **series master**: recurring instances are query projections
/// materialized only inside a rolling window, so indexing them individually
/// would bound a recurring event's searchability to that slice and flood
/// results with near-identical rows. The relevant occurrence is resolved at
/// enrichment time instead.
///
/// Calendar events carry no indexed content, so each term matches a title or
/// a person on the event ([`term_query`]): `name` holds the canonical copy's
/// title and `source_names` every copy's, so a shared calendar's bracketed
/// re-import of a member's event is found under either, and the organizer's
/// and attendees' names and addresses find it by who is on it. Access mirrors the soup
/// predicate: `owner_id == caller` or the event's `source_link_id` is one of
/// the caller's delegated inbox links. Events shared with the caller's
/// channels arrive as an explicit `ids_only` set instead.
pub(crate) struct CalendarEventQueryBuilder {
    inner: SearchQueryBuilder<CalendarEventSearchConfig>,
    /// No words to match: only the filters choose events.
    no_terms: bool,
    /// Whether a search of organizers alone, with no words, lists their
    /// events instead of failing for want of a title to match.
    lists_organizers_alone: bool,
    link_ids: Vec<String>,
    statuses: Vec<String>,
    organizer_emails: Vec<String>,
    organizer_calendars: OrganizerCalendars,
    excluded_organizer_emails: Vec<String>,
    excluded_organizer_calendars: OrganizerCalendars,
    attendee_emails: Vec<String>,
    tag_groups: Vec<Vec<String>>,
}

impl CalendarEventQueryBuilder {
    pub fn new(terms: Vec<String>) -> Self {
        Self {
            no_terms: terms.is_empty(),
            lists_organizers_alone: false,
            inner: SearchQueryBuilder::new(terms),
            link_ids: Vec::new(),
            statuses: Vec::new(),
            organizer_emails: Vec::new(),
            organizer_calendars: OrganizerCalendars::default(),
            excluded_organizer_emails: Vec::new(),
            excluded_organizer_calendars: OrganizerCalendars::default(),
            attendee_emails: Vec::new(),
            tag_groups: Vec::new(),
        }
    }

    /// Inbox links the caller may read through delegation. Combined with
    /// `owner_id` as an OR, so a delegate finds events on inboxes they were
    /// granted without owning the projection row.
    pub fn link_ids(mut self, link_ids: Vec<String>) -> Self {
        self.link_ids = link_ids;
        self
    }

    pub fn statuses(mut self, statuses: Vec<String>) -> Self {
        self.statuses = statuses;
        self
    }

    /// Narrows to these organizers, compared lowercased as they are indexed.
    pub fn organizer_emails(mut self, organizer_emails: Vec<String>) -> Self {
        self.organizer_emails = lowercased(organizer_emails);
        self
    }

    /// Also counts as organized by those people the events they made on
    /// these calendars, compared lowercased as they are indexed.
    pub fn organizer_calendars(mut self, organizer_calendars: OrganizerCalendars) -> Self {
        self.organizer_calendars = organizer_calendars.lowercased();
        self
    }

    /// Leaves out the events these organizers organized, compared
    /// lowercased as they are indexed.
    pub fn excluded_organizer_emails(mut self, excluded_organizer_emails: Vec<String>) -> Self {
        self.excluded_organizer_emails = lowercased(excluded_organizer_emails);
        self
    }

    /// Also leaves out the events made on these calendars by one of their
    /// creators, which count as organized by them.
    pub fn excluded_organizer_calendars(
        mut self,
        excluded_organizer_calendars: OrganizerCalendars,
    ) -> Self {
        self.excluded_organizer_calendars = excluded_organizer_calendars.lowercased();
        self
    }

    pub fn attendee_emails(mut self, attendee_emails: Vec<String>) -> Self {
        self.attendee_emails = attendee_emails;
        self
    }

    /// Lists the organizers' events when there are no words, as `from:`
    /// alone lists a sender's channel messages.
    pub fn lists_organizers_alone(mut self) -> Self {
        self.lists_organizers_alone = true;
        self
    }

    /// Tag groups every hit must meet, each by any one of its option ids.
    pub fn tag_groups(mut self, tag_groups: Vec<Vec<String>>) -> Self {
        self.tag_groups = tag_groups;
        self
    }

    // Copy function signature from SearchQueryBuilder
    delegate_methods! {
        fn match_type(match_type: &str) -> Self;
        fn page(page: u32) -> Self;
        fn page_size(page_size: u32) -> Self;
        fn user_id(user_id: &str) -> Self;
        fn collapse(collapse: bool) -> Self;
        fn ids(ids: Vec<String>) -> Self;
        fn ids_only(ids_only: bool) -> Self;
        fn excluded_terms(excluded_terms: Vec<String>) -> Self;
    }

    pub fn build_bool_query<'a>(&'a self) -> Result<BoolQueryBuilder<'a>> {
        let mut bool_query = BoolQueryBuilder::new();

        // Only search on the calendar events alias.
        bool_query.filter(QueryType::term(
            "_index",
            CalendarEventSearchConfig::ENTITY_INDEX
                .index_name()
                .to_string(),
        ));

        // Access control. `ids_only` means the caller already resolved an
        // explicit id set, so the shared builder's id filter is authoritative
        // and the link/owner clause would only narrow it further.
        if self.inner.ids_only {
            bool_query.filter(
                self.inner
                    .build_filter_query(CalendarEventSearchConfig::USER_ID_KEY)?,
            );
        } else {
            // An event is visible when the caller owns the projection or the
            // event's source link is delegated to them. Two disjoint fields,
            // so this cannot go through `build_filter_query` — that ORs a
            // single user-id field against an entity-id list.
            let mut access = BoolQueryBuilder::new();
            access.minimum_should_match(1);
            access.should(QueryType::term(
                CalendarEventSearchConfig::USER_ID_KEY
                    .expect("calendar events declare a user id key")
                    .to_string(),
                self.inner.user_id.clone(),
            ));
            if !self.link_ids.is_empty() {
                access.should(QueryType::terms("source_link_id", self.link_ids.clone()));
            }
            bool_query.filter(access.build().into());

            // An explicit id list narrows within what the caller can see.
            if !self.inner.ids.is_empty() {
                bool_query.filter(QueryType::terms("entity_id", self.inner.ids.clone()));
            }
        }

        if !self.statuses.is_empty() {
            bool_query.filter(QueryType::terms("status", self.statuses.clone()));
        }

        if let Some(organizers) = organizer_query(&self.organizer_emails, &self.organizer_calendars)
        {
            bool_query.filter(organizers);
        }
        if let Some(organizers) = organizer_query(
            &self.excluded_organizer_emails,
            &self.excluded_organizer_calendars,
        ) {
            bool_query.must_not(organizers);
        }

        if !self.attendee_emails.is_empty() {
            bool_query.filter(QueryType::terms(
                "attendee_emails",
                self.attendee_emails.clone(),
            ));
        }

        // Tag filter: nested clause(s) matching the option ids in
        // `properties.values`, with no definition_id constraint.
        if let Some(nested) = build_tag_filter(&self.tag_groups) {
            bool_query.filter(nested);
        }

        let query_key = QueryKey::from_match_type(&self.inner.match_type)?;

        // Every term must match a title or a person on the event.
        let organizers_alone =
            self.lists_organizers_alone && self.no_terms && self.names_organizers();
        if !organizers_alone {
            if self.inner.terms.is_empty() {
                return Err(OpensearchClientError::NoTermsProvided);
            }
            for term in &self.inner.terms {
                bool_query.must(term_query(query_key, term));
            }
        }

        // A term a minus left out drops every event it would match.
        for term in &self.inner.excluded_terms {
            bool_query.must_not(term_query(query_key, term));
        }

        Ok(bool_query)
    }

    /// Whether the search names any organizer, to require or to leave out.
    fn names_organizers(&self) -> bool {
        !self.organizer_emails.is_empty()
            || !self.organizer_calendars.is_empty()
            || !self.excluded_organizer_emails.is_empty()
            || !self.excluded_organizer_calendars.is_empty()
    }
}

/// The events organized from one of `emails`, or made on one of `calendars`
/// by one of its creators.
fn organizer_query<'a>(emails: &[String], calendars: &OrganizerCalendars) -> Option<QueryType<'a>> {
    let by_address = (!emails.is_empty()).then(|| QueryType::terms(ORGANIZER_KEY, emails.to_vec()));
    if calendars.is_empty() {
        return by_address;
    }
    let mut made_on = BoolQueryBuilder::new();
    made_on.filter(QueryType::terms(ORGANIZER_KEY, calendars.calendars.clone()));
    made_on.filter(QueryType::terms(CREATOR_KEY, calendars.creators.clone()));
    let mut either = BoolQueryBuilder::new();
    either.minimum_should_match(1);
    if let Some(by_address) = by_address {
        either.should(by_address);
    }
    either.should(made_on.build().into());
    Some(either.build().into())
}

/// What one typed term matches: a title, as titles always matched, the name
/// of a guest or the organizer, by the same rules, or the start of one of
/// their addresses ([`address_query`]). `source_names` holds the canonical
/// title too, so a term per field matches exactly what all terms in `name` or
/// all in `source_names` did.
fn term_query<'a>(query_key: QueryKey, term: &str) -> QueryType<'a> {
    let mut alternatives = BoolQueryBuilder::new();
    alternatives.minimum_should_match(1);
    for field in TERM_TEXT_FIELDS {
        alternatives.should(create_query(CreateQueryParams {
            query_key,
            field,
            term,
        }));
    }
    if let Some(addresses) = address_query(query_key, term) {
        alternatives.should(addresses);
    }
    alternatives.build().into()
}

/// The guests and organizers a term names by address, both indexed
/// lowercased. A partial term of at least [`MIN_PREFIX_LEN`] characters, or
/// one holding the `@` (`a@`), matches the start of an address (`teo`,
/// `teo@ex`); a shorter one only an address whose part before the `@` it is,
/// as a short title term matches only whole words. An exact term is a whole
/// address or the whole part before the `@`. Never the domain alone: the
/// searcher's own domain is in nearly every event. A term with a space or in
/// regexp mode names no address.
pub(crate) fn address_query<'a>(query_key: QueryKey, term: &str) -> Option<QueryType<'a>> {
    let term = term.to_lowercase();
    if term.is_empty() || term.chars().any(char::is_whitespace) {
        return None;
    }
    let escaped = escape_wildcard(&term);
    let patterns = match query_key {
        QueryKey::Regexp => return None,
        QueryKey::MatchPhrasePrefix
            if term.contains('@') || term.chars().count() >= MIN_PREFIX_LEN =>
        {
            vec![format!("{escaped}*")]
        }
        QueryKey::MatchPhrasePrefix => vec![format!("{escaped}@*")],
        QueryKey::MatchPhrase if term.contains('@') => vec![escaped],
        QueryKey::MatchPhrase => vec![format!("{escaped}@*")],
    };

    let mut addresses = BoolQueryBuilder::new();
    addresses.minimum_should_match(1);
    for field in TERM_ADDRESS_FIELDS {
        for pattern in &patterns {
            addresses.should(QueryType::wildcard(field, pattern.clone(), false));
        }
    }
    Some(addresses.build().into())
}

/// The addresses any of `terms` names ([`address_query`]), for the
/// highlighter: an organizer or attendee filter names addresses too, and
/// without its own query the highlighter would mark those on every hit.
pub(crate) fn addresses_named_query<'a>(
    query_key: QueryKey,
    terms: &[String],
) -> Option<QueryType<'a>> {
    let mut named = BoolQueryBuilder::new();
    named.minimum_should_match(1);
    let mut any = false;
    for query in terms
        .iter()
        .filter_map(|term| address_query(query_key, term))
    {
        named.should(query);
        any = true;
    }
    any.then(|| named.build().into())
}

/// `text` with every character a wildcard pattern reads as syntax escaped.
fn escape_wildcard(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '*' | '?' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    escaped
}

/// The `_source` fields of a calendar event doc as returned by search.
///
/// `source_link_id` and `ical_uid` are deliberately required, not optional.
/// [`super::unified::UnifiedSearchIndex`] is an untagged enum, so a variant
/// matches on doc shape alone; both fields are NOT NULL in Postgres and
/// unique to calendar docs, which keeps this variant from swallowing another
/// index's hits regardless of where it sits in the variant order.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub(crate) struct CalendarEventIndex {
    pub entity_id: uuid::Uuid,
    /// The series title, indexed as `name` so it sits in the shared unified
    /// highlight field list alongside every other entity's title field.
    pub name: String,
    pub owner_id: String,
    pub source_link_id: String,
    pub ical_uid: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub is_recurring: bool,
    #[serde(default)]
    pub starts_at_millis: Option<i64>,
    #[serde(default)]
    pub ends_at_millis: Option<i64>,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub updated_at_millis: Option<i64>,
}

#[derive(Debug, Default)]
pub struct CalendarEventSearchArgs {
    pub terms: Vec<String>,
    pub user_id: String,
    pub calendar_event_ids: Vec<String>,
    pub link_ids: Vec<String>,
    pub statuses: Vec<String>,
    pub organizer_emails: Vec<String>,
    pub organizer_calendars: OrganizerCalendars,
    /// Organizers whose events are left out.
    pub excluded_organizer_emails: Vec<String>,
    /// Calendars whose events made there by one of their creators are left
    /// out too.
    pub excluded_organizer_calendars: OrganizerCalendars,
    pub attendee_emails: Vec<String>,
    pub page: u32,
    pub page_size: u32,
    pub match_type: String,
    pub collapse: bool,
    pub ids_only: bool,
    pub tag_groups: Vec<Vec<String>>,
}

impl From<CalendarEventSearchArgs> for CalendarEventQueryBuilder {
    fn from(args: CalendarEventSearchArgs) -> Self {
        CalendarEventQueryBuilder::new(args.terms)
            .match_type(&args.match_type)
            .page_size(args.page_size)
            .page(args.page)
            .user_id(&args.user_id)
            .ids(args.calendar_event_ids)
            .link_ids(args.link_ids)
            .statuses(args.statuses)
            .organizer_emails(args.organizer_emails)
            .organizer_calendars(args.organizer_calendars)
            .excluded_organizer_emails(args.excluded_organizer_emails)
            .excluded_organizer_calendars(args.excluded_organizer_calendars)
            .attendee_emails(args.attendee_emails)
            .collapse(args.collapse)
            .ids_only(args.ids_only)
            .tag_groups(args.tag_groups)
    }
}

#[cfg(test)]
mod test;
