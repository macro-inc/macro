//! Operators typed into any search that choose the kinds of item it reaches
//! and narrow them: `type:task`, `status:in_progress`, `priority:high`,
//! `assignee:me`, `author:ana@example.com`, `tag:finance`,
//! `inbox:ana@example.com`, `in:#launch`, in a search that reaches channels,
//! calls or calendar events, `from:me`, and in one that reaches channels or
//! calls, `in:launch`.
//!
//! They are read before the email operators ([`super::email_operators`]),
//! from the same terms, so the same typed text searches the same way from
//! every caller. `OR` (in any case) between two of the same operator joins
//! their values (`tag:a OR tag:b`); repeated without it, each must hold
//! (`tag:a tag:b`), except for the operators an item has one value of
//! (`type:`, `status:`, `priority:`), whose values are alternatives however
//! they are repeated (`type:task type:doc`). Anywhere else `OR` joins
//! nothing and is no word to find either, so `tea OR coffee` finds what
//! holds both words; only a search with no other word to find (`OR -draft`)
//! looks for it.
//! A term that names no operator, or one with an invalid value, stays a
//! search term, and so do a `from:` and an `in:` that the email operators
//! read.
//! `type:` names the kinds outright; every other operator narrows the search
//! to the kinds it applies to. Without a `type:`, `author:` names a task's
//! creator, unless another operator applies to no task: beside `from:` it
//! names an event's organizer. `assignee:`, `author:` and `from:` take `me`,
//! an address, or a person's name, which names the people it names in the
//! caller's directory once the search has its turn. On a calendar event,
//! `from:` and `author:` name its organizer, by address: an address as
//! typed, a person by their Macro address, and `me` by the address of each
//! of the caller's own inboxes, as Mail's `from:me` reads it, and by each
//! Google group calendar those inboxes can write for the events the caller
//! created there, since Google names the calendar as their organizer.
//! `agent:` takes an agent's name or `@handle` and finds the tasks whose
//! Agent field holds an agent of the caller's it names; an `assignee:` name
//! that names no person but names an agent finds that agent's tasks the same
//! way, since agents are never assignees. Repeated, `agent:` values are
//! alternatives, as a task has one agent.
//! A minus before `from:`, `author:` or `assignee:` (`-from:me`) leaves out
//! what the operator names, on the kinds it applies to, which it narrows the
//! search to as the operator without the minus does. A minus before any
//! other operator leaves out the term as a word ([`super::terms::left_out`]).

use item_filters::ast::document::resolve_file_types;
use item_filters::{CallFilters, CallStatus};
use macro_user_id::user_id::MacroUserId;
use models_search::MatchType;
use models_search::unified::{SearchEntityFilters, is_searchable_file_type};
use nom::{
    IResult, Parser, bytes::complete::take_while1, character::complete::char,
    combinator::all_consuming,
};
use opensearch_client::search::calendar_events::OrganizerCalendars;
use opensearch_client::search::documents::PropertyFilterArg;
use system_properties::{PriorityOption, StatusOption, SystemPropertyKey};
use uuid::Uuid;

use item_filters::{EmailLabelMatch, EmailTextMatch, EmailTextPart};

use super::email_operators::{name_and_value, names_mail_view, reads_as_email_operator};
use super::terms::{left_out, names_something};
use crate::api::search::simple::SearchError;
use crate::domain::operator_names::{NamedIds, TypedNames};

#[cfg(test)]
mod test;

/// The term that joins two values of one operator.
const OR: &str = "OR";

/// The sub type that marks a document as a task.
const TASK_SUB_TYPE: &str = "task";

/// Most `in:#` channel names one search looks up.
pub(in crate::api::search) const MAX_CHANNEL_NAMES: usize = 5;

/// Most distinct people's names one search looks up: each reads the caller's
/// whole directory (about 0.3 s for the largest dev directory).
pub(in crate::api::search) const MAX_PERSON_NAMES: usize = 5;

/// A set of the kinds of item a search reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::api::search) struct Kinds(u8);

impl Kinds {
    const DOCUMENTS: Self = Self(1);
    const TASKS: Self = Self(1 << 1);
    const EMAIL: Self = Self(1 << 2);
    const CHANNELS: Self = Self(1 << 3);
    const CALLS: Self = Self(1 << 4);
    const FOLDERS: Self = Self(1 << 5);
    const AGENTS: Self = Self(1 << 6);
    const CALENDAR: Self = Self(1 << 7);
    const ALL: Self = Self(u8::MAX);
    const NONE: Self = Self(0);
    /// The kinds that say who sent or organized them: `from:` reads only
    /// where the search reaches one, except a `from:` of `me` and addresses
    /// or a `-from:` joined by `OR`, which mail meets too
    /// ([`reads_mail_senders`]).
    const WITH_SENDERS: Self = Self::CHANNELS.or(Self::CALLS).or(Self::CALENDAR);
    /// The kinds `in:` names the channel of.
    const IN_CHANNELS: Self = Self::CHANNELS.or(Self::CALLS);
    /// The kinds tags are indexed on: every kind but channels.
    const TAGGED: Self = Self(!Self::CHANNELS.0);

    const fn or(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    const fn and(self, other: Self) -> Self {
        Self(self.0 & other.0)
    }

    const fn has(self, kinds: Self) -> bool {
        self.0 & kinds.0 != 0
    }

    /// The kinds `filters` search.
    fn searched(filters: &SearchEntityFilters) -> Self {
        [
            (
                filters.should_include_documents,
                Self::DOCUMENTS.or(Self::TASKS),
            ),
            (filters.should_include_emails, Self::EMAIL),
            (filters.should_include_channels, Self::CHANNELS),
            (filters.should_include_call_records, Self::CALLS),
            (filters.should_include_projects, Self::FOLDERS),
            (
                filters.should_include_chats || filters.should_include_agent_sessions,
                Self::AGENTS,
            ),
            (filters.should_include_calendar_events, Self::CALENDAR),
        ]
        .into_iter()
        .filter(|(searched, _)| *searched)
        .fold(Self::NONE, |kinds, (_, kind)| kinds.or(kind))
    }

    /// The kind a lowercased `name` names: its name, its plural, the Search
    /// view's name for it (`documents`, `mail`), or what people call its
    /// items (calendar `events` and `meetings`).
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "doc" | "docs" | "document" | "documents" => Self::DOCUMENTS,
            "task" | "tasks" => Self::TASKS,
            "email" | "emails" | "mail" => Self::EMAIL,
            "channel" | "channels" => Self::CHANNELS,
            "call" | "calls" => Self::CALLS,
            "folder" | "folders" => Self::FOLDERS,
            "agent" | "agents" => Self::AGENTS,
            "calendar" | "calendars" | "event" | "events" | "meeting" | "meetings" => {
                Self::CALENDAR
            }
            _ => return None,
        })
    }
}

/// The file types `type:` names, as Drive's file type filter groups them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileKind {
    Markdown,
    Canvas,
    Spreadsheet,
    Code,
    Image,
    Pdf,
    Docx,
    Video,
    Snippet,
    Skill,
    Other,
}

impl FileKind {
    /// The file type a lowercased `name` names, by Drive's name for it, its
    /// plural, or its extension.
    fn named(name: &str) -> Option<Self> {
        Some(match name {
            "markdown" | "md" => Self::Markdown,
            "canvas" | "canvases" => Self::Canvas,
            "spreadsheet" | "spreadsheets" => Self::Spreadsheet,
            "code" => Self::Code,
            "image" | "images" => Self::Image,
            "pdf" | "pdfs" => Self::Pdf,
            "docx" => Self::Docx,
            "video" | "videos" => Self::Video,
            "snippet" | "snippets" => Self::Snippet,
            "skill" | "skills" => Self::Skill,
            "other" => Self::Other,
            _ => return None,
        })
    }

    /// The file types it covers as the document filters take them: an
    /// extension or an `assoc:` group.
    fn file_types(self) -> &'static [&'static str] {
        match self {
            Self::Markdown | Self::Snippet | Self::Skill => &["md"],
            Self::Canvas => &["canvas"],
            Self::Spreadsheet => &["spreadsheet"],
            Self::Code => &["assoc:code"],
            Self::Image => &["assoc:image"],
            Self::Pdf => &["pdf"],
            Self::Docx => &["docx"],
            Self::Video => &["assoc:video"],
            Self::Other => &["assoc:other"],
        }
    }

    /// The document sub type it is: a snippet or a skill is a Markdown
    /// document of that sub type.
    fn sub_type(self) -> Option<&'static str> {
        match self {
            Self::Snippet => Some("snippet"),
            Self::Skill => Some("skill"),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Name {
    Type,
    Status,
    Priority,
    Assignee,
    Agent,
    Author,
    Tag,
    Inbox,
    Channel,
    From,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Person {
    Me,
    /// The lowercased user id of the person an address names.
    User(String),
    /// A name, lowercased: the people it names in the caller's directory,
    /// resolved once the search has its turn.
    Named(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Kind(Kinds),
    /// Documents of a file type.
    FileKind(FileKind),
    TaskStatus(StatusOption),
    CallStatus(CallStatus),
    Priority(PriorityOption),
    Person(Person),
    /// A tag name, an inbox address or a channel name, resolved for the
    /// caller once the search has its turn.
    Name(String),
    /// A name `in:` gives without a `#`: the channel called that, or the
    /// Mail label, each kind matched by its own.
    ChannelOrLabel(String),
}

/// One operator, or several of the same joined by `OR`, with the terms it
/// was read from.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Group {
    name: Name,
    values: Vec<Value>,
    terms: Vec<String>,
    /// How many operators were typed: `status:open` is one with three values.
    typed: usize,
    /// A minus stood before it: it leaves out what it names.
    exclude: bool,
}

impl Group {
    /// The kinds this operator can apply to.
    fn applies(&self) -> Kinds {
        let kinds = self.values.iter().fold(Kinds::NONE, |kinds, value| {
            kinds.or(match (self.name, value) {
                (_, Value::Kind(kinds)) => *kinds,
                (_, Value::FileKind(_)) => Kinds::DOCUMENTS,
                (_, Value::CallStatus(_)) => Kinds::CALLS,
                (Name::Author, _) => Kinds::DOCUMENTS.or(Kinds::TASKS).or(Kinds::CALENDAR),
                (Name::Status | Name::Priority | Name::Assignee | Name::Agent, _) => Kinds::TASKS,
                (Name::Tag, _) => Kinds::TAGGED,
                (Name::Inbox, _) => Kinds::EMAIL,
                (Name::Channel, _) => Kinds::IN_CHANNELS,
                (Name::From, _) => Kinds::WITH_SENDERS,
                (Name::Type, _) => Kinds::NONE,
            })
        });
        if self.reaches_email() {
            kinds.or(Kinds::EMAIL)
        } else {
            kinds
        }
    }

    /// Whether a `from:` or an `in:` applies to email too: mail meets one
    /// sender by its From and one name without a `#` by its label, and of
    /// several joined by `OR`, `me` and addresses by one condition any of
    /// them meets; neither of two names or labels, since its conditions all
    /// must hold. A `from:` after a minus leaves out each of its senders,
    /// which mail can.
    fn reaches_email(&self) -> bool {
        match self.name {
            Name::From => self.exclude || self.values.len() == 1 || self.joins_mail_senders(),
            Name::Channel => self.label().is_some(),
            _ => false,
        }
    }

    /// Whether this `from:` joins `me` and addresses by `OR`, which mail
    /// meets by one condition.
    fn joins_mail_senders(&self) -> bool {
        self.name == Name::From
            && !self.exclude
            && self.values.len() > 1
            && self
                .values
                .iter()
                .all(|value| matches!(value, Value::Person(Person::Me | Person::User(_))))
    }

    /// Whether this `-from:` joins senders by `OR`, each of whom mail
    /// leaves out by its own condition.
    fn leaves_out_senders(&self) -> bool {
        self.name == Name::From && self.exclude && self.values.len() > 1
    }

    /// The Mail label an `in:` names: its one name without a `#`.
    fn label(&self) -> Option<&str> {
        let mut labels = self.values.iter().filter_map(|value| match value {
            Value::ChannelOrLabel(name) => Some(name.as_str()),
            _ => None,
        });
        let label = labels.next()?;
        labels.next().is_none().then_some(label)
    }

    /// The kinds this operator narrows a search to when no `type:` names
    /// them: those it applies to, except that `author:` means a task's
    /// creator, as the Created by filter does.
    fn implied(&self) -> Kinds {
        match self.name {
            Name::Author => Kinds::TASKS,
            _ => self.applies(),
        }
    }

    fn call_statuses(&self) -> Vec<CallStatus> {
        let mut statuses: Vec<CallStatus> = Vec::new();
        for value in &self.values {
            if let Value::CallStatus(status) = value
                && !statuses.contains(status)
            {
                statuses.push(*status);
            }
        }
        statuses
    }

    fn option_ids(&self) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        for value in &self.values {
            let id = match value {
                Value::TaskStatus(status) => status.uuid(),
                Value::Priority(priority) => priority.uuid(),
                _ => continue,
            };
            let id = id.to_string();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    /// The user ids of the people this operator names by `me` or an
    /// address, `me` being `user_id`; the people a name names come with
    /// [`apply_names`].
    fn user_ids(&self, user_id: &str) -> Vec<String> {
        let mut ids: Vec<String> = Vec::new();
        for value in &self.values {
            let id = match value {
                Value::Person(Person::Me) => user_id.to_lowercase(),
                Value::Person(Person::User(id)) => id.clone(),
                _ => continue,
            };
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ids
    }

    /// Whether this operator names an event's organizer: `from:` and
    /// `author:`, wherever the search reaches calendar events.
    fn names_organizer(&self) -> bool {
        matches!(self.name, Name::From | Name::Author)
    }

    fn names_me(&self) -> bool {
        self.values.contains(&Value::Person(Person::Me))
    }

    /// The addresses this operator gives, lowercased.
    fn addresses(&self) -> Vec<String> {
        let mut addresses: Vec<String> = Vec::new();
        for value in &self.values {
            if let Value::Person(Person::User(user_id)) = value {
                let address = user_address(user_id).to_string();
                if !addresses.contains(&address) {
                    addresses.push(address);
                }
            }
        }
        addresses
    }

    /// Whether the organizers this operator names are known only once the
    /// caller's own organizers (`me`) or a person's name resolve.
    fn organizers_resolve(&self) -> bool {
        self.names_me() || self.names_people()
    }

    /// The names of people this operator gives, lowercased.
    fn person_names(&self) -> impl Iterator<Item = &str> {
        self.values.iter().filter_map(|value| match value {
            Value::Person(Person::Named(name)) => Some(name.as_str()),
            _ => None,
        })
    }

    /// Whether a name stands among this operator's people, so its people are
    /// known only once the names resolve.
    fn names_people(&self) -> bool {
        self.person_names().next().is_some()
    }

    fn names(&self) -> impl Iterator<Item = &str> {
        self.values.iter().filter_map(|value| match value {
            Value::Name(name) | Value::ChannelOrLabel(name) => Some(name.as_str()),
            _ => None,
        })
    }
}

fn not_at_or_space(c: char) -> bool {
    c != '@' && !c.is_whitespace()
}

/// `value` when it is an address: something, `@`, something.
fn address(value: &str) -> Option<&str> {
    let parsed: IResult<&str, _> = all_consuming((
        take_while1(not_at_or_space),
        char('@'),
        take_while1(not_at_or_space),
    ))
    .parse(value);
    parsed.ok().map(|_| value)
}

/// The address of the person `user_id` names.
fn user_address(user_id: &str) -> &str {
    user_id.strip_prefix("macro|").unwrap_or(user_id)
}

/// The person a lowercased `value` names: `me`, an address, or a name
/// (anything with a letter or digit and no `@`), whose people the caller's
/// directory says.
fn person(value: &str) -> Option<Person> {
    if value == "me" {
        return Some(Person::Me);
    }
    if !value.contains('@') {
        return value
            .chars()
            .any(char::is_alphanumeric)
            .then(|| Person::Named(value.to_string()));
    }
    let user_id = format!("macro|{}", address(value)?);
    let user_id = MacroUserId::parse_from_str(&user_id).ok()?.lowercase();
    Some(Person::User(user_id.as_ref().to_string()))
}

/// The statuses a lowercased `value` names: a call's (`missed`), or a task's
/// by its id (`in_progress`) or by the name the app shows, a space or a
/// hyphen between its words (`in progress`), and the words people use for
/// them: `done` is completed, `todo` not started, `cancelled` canceled, and
/// `open` every status of a task still being worked on.
fn statuses(value: &str) -> Option<Vec<Value>> {
    let id: String = value
        .trim()
        .chars()
        .map(|c| if c == ' ' || c == '-' { '_' } else { c })
        .collect();
    let task = |status| vec![Value::TaskStatus(status)];
    Some(match id.as_str() {
        "missed" => vec![Value::CallStatus(CallStatus::Missed)],
        "attended" => vec![Value::CallStatus(CallStatus::Attended)],
        "unattended" => vec![Value::CallStatus(CallStatus::Unattended)],
        "done" => task(StatusOption::Completed),
        "todo" | "to_do" => task(StatusOption::NotStarted),
        "cancelled" => task(StatusOption::Canceled),
        "open" => vec![
            Value::TaskStatus(StatusOption::NotStarted),
            Value::TaskStatus(StatusOption::InProgress),
            Value::TaskStatus(StatusOption::InReview),
        ],
        id => task(StatusOption::try_from(id).ok()?),
    })
}

fn priority(value: &str) -> Option<PriorityOption> {
    Some(match value {
        "low" => PriorityOption::Low,
        "medium" => PriorityOption::Medium,
        "high" => PriorityOption::High,
        "urgent" => PriorityOption::Urgent,
        _ => return None,
    })
}

/// An operator read from a term: its name, the values it names, and whether
/// a minus stood before it.
type Read = (Name, Vec<Value>, bool);

/// Whether a minus before the operator `name` leaves out what it names: the
/// people `from:`, `author:` and `assignee:` name. Before any other it
/// leaves out the term as a word.
fn leaves_out(name: Name) -> bool {
    matches!(name, Name::From | Name::Author | Name::Assignee)
}

/// The operator `term` names, if it is one with a valid value, and the
/// values it names: one, but `status:open` names several.
fn operator(term: &str) -> Option<Read> {
    let (exclude, term) = match left_out(term) {
        Some(body) => (true, body),
        None => (false, term),
    };
    let (name, values) = included_operator(term)?;
    (!exclude || leaves_out(name)).then_some((name, values, exclude))
}

fn included_operator(term: &str) -> Option<(Name, Vec<Value>)> {
    let (name, value) = name_and_value(term).ok()?;
    if !names_something(value) {
        return None;
    }
    let lowered = value.to_lowercase();
    let name = match name.to_ascii_lowercase().as_str() {
        "type" => Name::Type,
        "status" => Name::Status,
        "priority" => Name::Priority,
        "assignee" => Name::Assignee,
        "agent" => Name::Agent,
        "author" => Name::Author,
        "tag" => Name::Tag,
        "inbox" => Name::Inbox,
        "in" => Name::Channel,
        "from" => Name::From,
        _ => return None,
    };
    if name == Name::Status {
        return Some((name, statuses(&lowered)?));
    }
    let value = match name {
        Name::Type => match Kinds::named(&lowered) {
            Some(kinds) => Value::Kind(kinds),
            None => Value::FileKind(FileKind::named(&lowered)?),
        },
        Name::Status => return None,
        Name::Priority => Value::Priority(priority(&lowered)?),
        Name::Assignee | Name::Author | Name::From => Value::Person(person(&lowered)?),
        Name::Tag | Name::Agent => Value::Name(value.to_string()),
        Name::Inbox => Value::Name(address(&lowered)?.to_string()),
        // `in:` without a `#` names a Mail view, or a channel or label.
        Name::Channel => match value.strip_prefix('#') {
            Some(channel) if names_something(channel) => Value::Name(channel.to_string()),
            Some(_) => return None,
            None if names_mail_view(&lowered) => return None,
            None => Value::ChannelOrLabel(value.to_string()),
        },
    };
    Some((name, vec![value]))
}

/// Whether an item has one value of the operator `name`, so its values
/// repeated are alternatives: `type:task type:doc` is tasks or docs.
fn takes_one_value(name: Name) -> bool {
    matches!(
        name,
        Name::Type | Name::Status | Name::Priority | Name::Agent
    )
}

pub(in crate::api::search) fn is_or(term: &str) -> bool {
    term.eq_ignore_ascii_case(OR)
}

enum Entry {
    Word(String),
    Operator(Group),
    /// Where a repeated operator stood that joined the group at this index,
    /// so an `OR` beside it reads its neighbours in the order typed.
    Folded(usize),
}

/// `terms` as words and operators, joining an operator to the one before it
/// when `OR` stands between two of the same name, and to any before it of
/// the same name that [`takes_one_value`].
fn entries(terms: Vec<String>) -> Vec<Entry> {
    let mut entries = joined_entries(terms);
    entries.retain(|entry| !matches!(entry, Entry::Folded(_)));
    entries
}

fn joined_entries(terms: Vec<String>) -> Vec<Entry> {
    let mut entries: Vec<Entry> = Vec::new();
    let mut terms = terms.into_iter().peekable();
    while let Some(term) = terms.next() {
        let mut read_terms = vec![term];
        let read = match operator(&read_terms[0]) {
            Some(read) => Some(read),
            // A status the app shows in two words, typed without quotes.
            None => match terms.peek() {
                Some(next) if is_status_start(&read_terms[0]) => {
                    let joined = format!("{} {next}", read_terms[0]);
                    let read = operator(&joined);
                    if read.is_some()
                        && let Some(next) = terms.next()
                    {
                        read_terms.push(next);
                    }
                    read
                }
                _ => None,
            },
        };
        let Some((name, values, exclude)) = read else {
            entries.extend(read_terms.into_iter().map(Entry::Word));
            continue;
        };
        let same = |entry: &Entry| matches!(entry, Entry::Operator(group) if group.name == name && group.exclude == exclude);
        // The group the operator before an `OR` stands for, by the order
        // typed. A minus is part of the operator: `-from:a OR -from:b` joins
        // into one that leaves out both, and `from:a OR -from:b` joins nothing.
        let joined_by_or = match entries.as_slice() {
            [.., Entry::Operator(_), Entry::Word(or)] if is_or(or) => Some(entries.len() - 2),
            [.., Entry::Folded(at), Entry::Word(or)] if is_or(or) => Some(*at),
            _ => None,
        }
        .filter(|&at| same(&entries[at]));
        if let Some(at) = joined_by_or
            && let Some(Entry::Word(or)) = entries.pop()
            && let Some(Entry::Operator(group)) = entries.get_mut(at)
        {
            group.values.extend(values);
            group.terms.push(or);
            group.terms.extend(read_terms);
            group.typed += 1;
            continue;
        }
        if takes_one_value(name)
            && let Some(at) = entries.iter().rposition(same)
            && let Some(Entry::Operator(group)) = entries.get_mut(at)
        {
            group.values.extend(values);
            group.terms.extend(read_terms);
            group.typed += 1;
            entries.push(Entry::Folded(at));
            continue;
        }
        entries.push(Entry::Operator(Group {
            name,
            values,
            terms: read_terms,
            typed: 1,
            exclude,
        }));
    }
    entries
}

/// Whether `term` starts a `status:` whose value may go on in the next word.
fn is_status_start(term: &str) -> bool {
    name_and_value(term)
        .is_ok_and(|(name, value)| name.eq_ignore_ascii_case("status") && names_something(value))
}

/// A search's terms with its operators read out of them.
#[derive(Debug, Default, PartialEq)]
pub(in crate::api::search) struct SearchOperators {
    /// The terms left to match.
    pub terms: Vec<String>,
    /// How many terms were operators, not counting `OR`.
    pub operators: usize,
    groups: Vec<Group>,
    /// The kinds `type:` named, when it named any.
    types: Option<Kinds>,
}

/// Reads the operators out of `terms`. `reachable` is the kinds the request
/// can reach. `from:` names senders and organizers only while the other
/// operators leave channels, calls or calendar events to search too, and
/// `in:` names channels only while they leave channels or calls; otherwise
/// they are Mail's, which the email operators read, or, with no email left,
/// still read, leaving nothing to find. A `from:` of `me` and
/// addresses, or a `-from:`, joined by `OR` is read beside email alone too,
/// which Mail's operators can't join, unless the request reaches only
/// email, as Mail's own field asks. No `OR` is left among the terms while
/// an operator, Mail's among them, or another word to find (not one a minus
/// leaves out) is. A term typed in quotes, as [`split_operator_terms`] keeps
/// it, is text to find, an `OR` among them: it names no operator and joins
/// nothing, and it stays in quotes among the terms, for Mail's reader and the
/// minus to pass over too, until [`as_searched`] takes them off.
///
/// [`split_operator_terms`]: super::terms::split_operator_terms
pub(in crate::api::search) fn read_search_operators(
    terms: Vec<String>,
    reachable: Kinds,
) -> SearchOperators {
    let entries = entries(terms);
    let types = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Operator(group) if group.name == Name::Type => Some(group.applies()),
            _ => None,
        })
        .reduce(Kinds::and);
    let implied = narrows_by_default(
        entries.iter().filter_map(|entry| match entry {
            Entry::Operator(group) => Some(group),
            _ => None,
        }),
        types,
    );
    let narrowed = entries
        .iter()
        .filter_map(|entry| match entry {
            Entry::Operator(group)
                if !matches!(group.name, Name::Type | Name::Channel | Name::From)
                    && readable(group, Kinds::NONE) =>
            {
                Some(narrowed_by(group, implied))
            }
            _ => None,
        })
        .fold(types.unwrap_or(Kinds::ALL), Kinds::and);
    let reached = narrowed.and(reachable);

    let mut read = SearchOperators {
        types,
        ..SearchOperators::default()
    };
    for entry in entries {
        match entry {
            Entry::Word(word) => read.terms.push(word),
            Entry::Folded(_) => {}
            Entry::Operator(group)
                if readable(&group, reached)
                    || reads_mail_senders(&group, reached, reachable)
                    || reads_beside_other_kinds(&group, reached, reachable) =>
            {
                read.operators += group.typed;
                read.groups.push(group);
            }
            Entry::Operator(group) => read.terms.extend(group.terms),
        }
    }
    let finds_a_word =
        |term: &String| !is_or(term) && (left_out(term).is_none() || reads_as_email_operator(term));
    if read.operators > 0 || read.terms.iter().any(finds_a_word) {
        read.terms.retain(|term| !is_or(term));
    }
    read
}

/// Whether `groups` narrow a search by the kinds they imply (`author:` a
/// task's creator) rather than every kind they apply to: while no `type:`
/// names kinds and every other operator applies to tasks too. Beside one
/// that applies to no task, as `from:` does, each keeps the kinds it applies
/// to, so `from:me author:me` finds the events the caller organized.
fn narrows_by_default<'a>(
    mut groups: impl Iterator<Item = &'a Group>,
    types: Option<Kinds>,
) -> bool {
    types.is_none()
        && groups.all(|group| {
            matches!(group.name, Name::Type | Name::Author) || group.applies().has(Kinds::TASKS)
        })
}

/// The kinds `group` narrows a search to: those it implies when the search
/// [`narrows_by_default`], else those it applies to.
fn narrowed_by(group: &Group, implied: bool) -> Kinds {
    if implied {
        group.implied()
    } else {
        group.applies()
    }
}

/// Whether `group` can apply where the search reaches the kinds `reached`.
/// A call has one status, so two different call statuses joined by `OR`
/// name no filter and stay words.
fn readable(group: &Group, reached: Kinds) -> bool {
    match group.name {
        Name::From => reached.has(Kinds::WITH_SENDERS),
        Name::Channel => reached.has(Kinds::IN_CHANNELS),
        Name::Status => group.call_statuses().len() <= 1,
        _ => true,
    }
}

/// Whether `group` is a `from:` joined by `OR` that meets the mail the
/// search reaches when nothing with a sender is left, as beside
/// `type:email`: of `me` and addresses, mail from any of them, and after a
/// minus, mail from none of its senders. Mail's operators can't join
/// senders, but a request that reaches only email, as Mail's own field
/// sends, keeps them.
fn reads_mail_senders(group: &Group, reached: Kinds, reachable: Kinds) -> bool {
    (group.joins_mail_senders() || group.leaves_out_senders())
        && reached.has(Kinds::EMAIL)
        && reachable != Kinds::EMAIL
}

/// Whether `group`, a `from:` or an `in:` beside operators that leave none of
/// the kinds it names, still reads where no email is left for Mail's
/// operators to read it: as a word it would only search for its own text.
/// The search then matches nothing, as no item meets both `from:me` and
/// `assignee:me`, or `type:task` and `from:me`.
fn reads_beside_other_kinds(group: &Group, reached: Kinds, reachable: Kinds) -> bool {
    let named = match group.name {
        Name::From => Kinds::WITH_SENDERS,
        Name::Channel => Kinds::IN_CHANNELS,
        _ => return false,
    };
    !reached.has(Kinds::EMAIL) && reachable.has(named)
}

/// The senders of one `from:` joined by `OR`, any of whom mail meets it
/// from: the caller's own inboxes when `me`, and `addresses`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::api::search) struct MailFrom {
    pub me: bool,
    pub addresses: Vec<String>,
}

/// What the operators add to a search besides its entity filters.
#[derive(Debug, Default)]
pub(in crate::api::search) struct TypedConditions {
    /// Task property filters, ANDed with the request's own.
    pub property_filters: Vec<PropertyFilterArg>,
    /// Sub types left out of the documents searched: tasks, for documents
    /// alone.
    pub excluded_sub_types: Vec<String>,
    /// `from:` named who posted or spoke, which only messages and call
    /// segments say, so a channel or call matched by its name alone cannot
    /// meet it.
    pub names_senders: bool,
    /// `from:me` named the caller, whose mail comes from one of their own
    /// inboxes, and `-from:me` left that mail out.
    pub from_me: Option<bool>,
    /// Each `from:` of `me` and addresses joined by `OR`: mail from any of
    /// one group's senders meets it, and every group must hold.
    pub mail_from: Vec<MailFrom>,
    /// What a minus before `from:`, `author:` or `assignee:` leaves out.
    pub left_out: LeftOut,
}

/// What a minus before `from:`, `author:` or `assignee:` leaves out, by the
/// field each kind says it by. Each holds what any of those operators
/// names, so `-from:a -from:b` and `-from:a OR -from:b` both leave out a
/// and b.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(in crate::api::search) struct LeftOut {
    /// Who sent a channel message or said a call segment, by user id.
    pub senders: Vec<String>,
    /// Who made a document or a task, by user id.
    pub owners: Vec<String>,
    /// Who a task is assigned to, by user id.
    pub assignees: Vec<String>,
    /// Who organized a calendar event, by address.
    pub organizers: Vec<String>,
    /// The events the caller made on their group calendars, which count as
    /// organized by them, when `me` is left out as an organizer.
    pub organizer_calendars: OrganizerCalendars,
}

impl LeftOut {
    /// With no word, leaves out each kind that `-from:` or `-author:` alone
    /// let the search list but that has nobody to list by: its only people
    /// were a name that names nobody, which leaves out nothing, and its
    /// index matches only words or people. `from:` of such a name leaves
    /// the kind out the same way.
    pub(in crate::api::search) fn leave_out_unlisted(&self, filters: &mut SearchEntityFilters) {
        if self.senders.is_empty() {
            filters.should_include_channels &= !filters.channel_filters.sender_ids.is_empty();
            filters.should_include_call_records &= !filters.call_filters.speaker_ids.is_empty();
        }
        if self.organizers.is_empty() && self.organizer_calendars.is_empty() {
            filters.should_include_calendar_events &=
                !filters.calendar_event_filters.organizers.is_empty();
        }
    }

    /// The task property filter matching the tasks assigned to any of the
    /// assignees, for the documents search to leave out.
    pub(in crate::api::search) fn assignee_filters(&self) -> Vec<PropertyFilterArg> {
        if self.assignees.is_empty() {
            return Vec::new();
        }
        vec![property_filter(
            SystemPropertyKey::ASSIGNEES_UUID,
            self.assignees.clone(),
        )]
    }
}

/// Adds each of `ids` to `list` once.
fn add_once<'a>(list: &mut Vec<String>, ids: impl IntoIterator<Item = &'a str>) {
    for id in ids {
        if !list.iter().any(|known| known == id) {
            list.push(id.to_string());
        }
    }
}

impl SearchOperators {
    /// The kinds the operators leave: those `type:` named, or every kind,
    /// narrowed by each other operator.
    fn kinds(&self) -> Kinds {
        let implied = narrows_by_default(self.groups.iter(), self.types);
        let mut kinds = self.types.unwrap_or(Kinds::ALL);
        for group in self.groups.iter().filter(|group| group.name != Name::Type) {
            kinds = kinds.and(narrowed_by(group, implied));
        }
        kinds
    }

    fn groups_named(&self, name: Name) -> impl Iterator<Item = &Group> {
        self.groups.iter().filter(move |group| group.name == name)
    }

    /// Whether a `from:` names senders in channels or calls, which can list
    /// what they sent or said with no word.
    pub(in crate::api::search) fn names_sender(&self) -> bool {
        self.groups.iter().any(|group| group.name == Name::From)
    }

    /// Whether a `from:` or an `author:` names an event's organizer, which
    /// can list the events they organized with no word.
    pub(in crate::api::search) fn names_organizer(&self) -> bool {
        self.groups.iter().any(Group::names_organizer)
    }

    /// Whether a `from:` or an `in:` without a `#` reaches email, which its
    /// conditions alone can search.
    pub(in crate::api::search) fn reaches_mail_alone(&self) -> bool {
        self.groups
            .iter()
            .any(|group| matches!(group.name, Name::From | Name::Channel) && group.reaches_email())
    }

    /// The names to look up before [`apply_names`] can apply them, leaving
    /// out people's names whose operator reaches no kind `filters` still
    /// search: each reads the caller's whole directory.
    pub(in crate::api::search) fn names_reaching(
        &self,
        filters: &SearchEntityFilters,
    ) -> TypedNames {
        let mut names = self.names();
        let events = filters.should_include_calendar_events;
        names.people = self
            .groups
            .iter()
            .filter(|group| match group.name {
                Name::From => {
                    filters.should_include_channels || filters.should_include_call_records || events
                }
                Name::Author => filters.should_include_documents || events,
                Name::Assignee => filters.should_include_documents,
                _ => false,
            })
            .flat_map(Group::person_names)
            .map(str::to_string)
            .collect();
        names.own_organizers = events
            && self
                .groups
                .iter()
                .any(|group| group.names_organizer() && group.names_me());
        // Agents work on tasks only.
        if !filters.should_include_documents {
            names.agents.clear();
        }
        names
    }

    /// The names to look up before [`apply_names`] can apply them.
    pub(in crate::api::search) fn names(&self) -> TypedNames {
        let collect = |name| -> Vec<String> {
            self.groups_named(name)
                .flat_map(Group::names)
                .map(str::to_string)
                .collect()
        };
        let people = [Name::Assignee, Name::Author, Name::From]
            .into_iter()
            .flat_map(|name| self.groups_named(name))
            .flat_map(Group::person_names)
            .map(str::to_string)
            .collect();
        // An `assignee:` name naming no person may name an agent.
        let agents = collect(Name::Agent)
            .into_iter()
            .chain(
                self.groups_named(Name::Assignee)
                    .filter(|group| !group.exclude)
                    .flat_map(Group::person_names)
                    .map(str::to_string),
            )
            .collect();
        TypedNames {
            tags: collect(Name::Tag),
            inboxes: collect(Name::Inbox),
            channels: collect(Name::Channel),
            people,
            agents,
            own_organizers: false,
        }
    }
}

/// `ids` narrowed to those in `wanted`, ignoring case, or `wanted` when
/// `ids` allows any. False when none is left.
fn narrow_ids(ids: &mut Vec<String>, wanted: &[String]) -> bool {
    if ids.is_empty() {
        ids.extend(wanted.iter().cloned());
    } else {
        ids.retain(|id| wanted.iter().any(|want| want.eq_ignore_ascii_case(id)));
    }
    !ids.is_empty()
}

fn narrow_call_status(filters: &mut CallFilters, status: CallStatus) -> bool {
    if filters.status.is_some_and(|set| set != status)
        || filters
            .attended
            .is_some_and(|attended| attended != (status == CallStatus::Attended))
    {
        return false;
    }
    filters.status = Some(status);
    true
}

/// Leaves out every kind the search reaches.
fn leave_out_everything(filters: &mut SearchEntityFilters) {
    filters.should_include_agent_sessions = false;
    filters.should_include_documents = false;
    filters.should_include_chats = false;
    filters.should_include_emails = false;
    filters.should_include_channels = false;
    filters.should_include_projects = false;
    filters.should_include_call_records = false;
    filters.should_include_calendar_events = false;
}

/// Keeps only the kinds in `kinds`, telling tasks apart from the rest of
/// the documents by their sub type.
fn narrow_kinds(filters: &mut SearchEntityFilters, kinds: Kinds, conditions: &mut TypedConditions) {
    let documents = kinds.has(Kinds::DOCUMENTS);
    let tasks = kinds.has(Kinds::TASKS);
    filters.should_include_documents &= documents || tasks;
    let sub_types = &mut filters.document_filters.sub_types;
    let asks_tasks_only = !sub_types.is_empty() && sub_types.iter().all(|t| t == TASK_SUB_TYPE);
    if tasks && !documents {
        if sub_types.is_empty() || sub_types.iter().any(|t| t == TASK_SUB_TYPE) {
            *sub_types = vec![TASK_SUB_TYPE.to_string()];
        } else {
            filters.should_include_documents = false;
        }
    } else if documents && !tasks {
        if asks_tasks_only {
            filters.should_include_documents = false;
        } else {
            sub_types.retain(|t| t != TASK_SUB_TYPE);
            conditions.excluded_sub_types = vec![TASK_SUB_TYPE.to_string()];
        }
    }
    filters.should_include_emails &= kinds.has(Kinds::EMAIL);
    filters.should_include_channels &= kinds.has(Kinds::CHANNELS);
    filters.should_include_call_records &= kinds.has(Kinds::CALLS);
    filters.should_include_projects &= kinds.has(Kinds::FOLDERS);
    filters.should_include_chats &= kinds.has(Kinds::AGENTS);
    filters.should_include_agent_sessions &= kinds.has(Kinds::AGENTS);
    filters.should_include_calendar_events &= kinds.has(Kinds::CALENDAR);
}

/// The `bot|<uuid>` ids of the agents `names` name, each once.
fn named_agents<'a>(names: impl Iterator<Item = &'a str>, named: &NamedIds) -> Vec<String> {
    let mut agents: Vec<String> = Vec::new();
    for id in names.flat_map(|name| named.agents(name)) {
        if !agents.contains(id) {
            agents.push(id.clone());
        }
    }
    agents
}

fn property_filter(definition: Uuid, values: Vec<String>) -> PropertyFilterArg {
    PropertyFilterArg {
        definition_id: definition.to_string(),
        values,
        date_range: None,
        has_date: None,
    }
}

/// Reads the operators out of a search's `terms` when its match type reads
/// plain words, and applies those that need no lookup to `filters`: the
/// kinds, task status, priority and assignees, authors, call status,
/// channel senders and call speakers, and event organizers named by address.
/// `user_id` is who `me` is. Returns the operators read, with the terms
/// left, those typed in quotes still in them, and the conditions they add.
pub(in crate::api::search) fn apply_search_operators(
    filters: &mut SearchEntityFilters,
    terms: Vec<String>,
    match_type: MatchType,
    user_id: &str,
) -> Result<(SearchOperators, TypedConditions), SearchError> {
    let mut conditions = TypedConditions::default();
    if !matches!(match_type, MatchType::Exact | MatchType::Partial) {
        let read = SearchOperators {
            terms,
            ..SearchOperators::default()
        };
        return Ok((read, conditions));
    }
    let read = read_search_operators(terms, Kinds::searched(filters));
    if read.operators == 0 {
        return Ok((read, conditions));
    }

    let names = read.names();
    if names.channels.len() > MAX_CHANNEL_NAMES {
        return Err(SearchError::TooManyChannelNames(MAX_CHANNEL_NAMES));
    }
    let mut person_names = names.people;
    person_names.sort_unstable();
    person_names.dedup();
    if person_names.len() > MAX_PERSON_NAMES {
        return Err(SearchError::TooManyPersonNames(MAX_PERSON_NAMES));
    }

    narrow_kinds(filters, read.kinds(), &mut conditions);
    // A call's speakers are known per segment, so meeting two `from:` needs a
    // call with a segment by each, which its search can't ask: refused when
    // `type:` asks for calls, and otherwise calls are left out. A `-from:`
    // only leaves out each segment its people said, which every segment can
    // meet.
    let senders_required = read
        .groups_named(Name::From)
        .filter(|group| !group.exclude)
        .count();
    if senders_required > 1 && filters.should_include_call_records {
        if read.types.is_some_and(|types| types.has(Kinds::CALLS)) {
            return Err(SearchError::SpeakersDontCombine);
        }
        filters.should_include_call_records = false;
    }
    for group in &read.groups {
        if group.exclude {
            leave_out_people(group, filters, &mut conditions, user_id);
            continue;
        }
        match group.name {
            Name::Status => {
                let option_ids = group.option_ids();
                if !option_ids.is_empty() {
                    conditions
                        .property_filters
                        .push(property_filter(SystemPropertyKey::STATUS_UUID, option_ids));
                }
                if let [status] = group.call_statuses().as_slice()
                    && !narrow_call_status(&mut filters.call_filters, *status)
                {
                    filters.should_include_call_records = false;
                }
            }
            Name::Priority => conditions.property_filters.push(property_filter(
                SystemPropertyKey::PRIORITY_UUID,
                group.option_ids(),
            )),
            // People named by name narrow once the names resolve.
            Name::Assignee | Name::Author if group.names_people() => {}
            Name::Assignee => conditions.property_filters.push(property_filter(
                SystemPropertyKey::ASSIGNEES_UUID,
                group.user_ids(user_id),
            )),
            Name::Author => {
                if !narrow_ids(
                    &mut filters.document_filters.owners,
                    &group.user_ids(user_id),
                ) {
                    filters.should_include_documents = false;
                }
            }
            Name::From => {
                conditions.names_senders = true;
                if !group.names_people() {
                    narrow_senders(filters, &group.user_ids(user_id));
                }
                if group.reaches_email() {
                    apply_mail_sender(group, filters, &mut conditions);
                }
            }
            Name::Channel => {
                if let Some(label) = group.label() {
                    filters.email_filters.label_names.push(EmailLabelMatch {
                        name: label.to_string(),
                        exclude: false,
                    });
                }
            }
            Name::Type => apply_file_kinds(group, filters, &mut conditions)?,
            // Agents named by name narrow once the names resolve.
            Name::Tag | Name::Inbox | Name::Agent => {}
        }
    }
    // `me` and names narrow organizers once they resolve, in `apply_names`.
    for group in read
        .groups
        .iter()
        .filter(|group| !group.exclude && group.names_organizer() && !group.organizers_resolve())
    {
        narrow_organizers(filters, &group.addresses());
    }
    Ok((read, conditions))
}

/// Leaves out the people a `-from:`, `-author:` or `-assignee:` names by `me`
/// or an address, `me` being `user_id`, on each kind it applies to: senders
/// and speakers, documents' and tasks' makers, tasks' assignees, and event
/// organizers by address. People named by name, and `me` as an organizer,
/// are left out once they resolve, in [`leave_out_names`]. Mail leaves out
/// the sender as Mail's `-from:` does.
fn leave_out_people(
    group: &Group,
    filters: &mut SearchEntityFilters,
    conditions: &mut TypedConditions,
    user_id: &str,
) {
    let people = group.user_ids(user_id);
    let left_out = &mut conditions.left_out;
    match group.name {
        Name::From => {
            add_once(&mut left_out.senders, people.iter().map(String::as_str));
            conditions.names_senders = true;
            if group.reaches_email() {
                apply_mail_sender(group, filters, conditions);
            }
        }
        Name::Author => add_once(&mut left_out.owners, people.iter().map(String::as_str)),
        Name::Assignee => add_once(&mut left_out.assignees, people.iter().map(String::as_str)),
        _ => {}
    }
    if group.names_organizer() {
        let addresses = group.addresses();
        add_once(
            &mut conditions.left_out.organizers,
            addresses.iter().map(String::as_str),
        );
    }
}

/// Narrows the documents searched to the file types `type:` names, by Drive's
/// file type filter: a file type by its file types, a snippet or a skill by
/// its sub type. `doc` beside them keeps every document. A file type and a
/// sub type (a task's too) can't be alternatives in one document filter, so
/// those are refused.
fn apply_file_kinds(
    group: &Group,
    filters: &mut SearchEntityFilters,
    conditions: &mut TypedConditions,
) -> Result<(), SearchError> {
    let file_kinds: Vec<FileKind> = group
        .values
        .iter()
        .filter_map(|value| match value {
            Value::FileKind(kind) => Some(*kind),
            _ => None,
        })
        .collect();
    let names = |kinds: Kinds| {
        group
            .values
            .iter()
            .any(|value| matches!(value, Value::Kind(named) if named.has(kinds)))
    };
    if file_kinds.is_empty() || names(Kinds::DOCUMENTS) {
        return Ok(());
    }
    let (sub_typed, plain): (Vec<FileKind>, Vec<FileKind>) = file_kinds
        .into_iter()
        .partition(|kind| kind.sub_type().is_some());
    let mut sub_types: Vec<String> = sub_typed
        .iter()
        .filter_map(|kind| kind.sub_type())
        .map(str::to_string)
        .collect();
    if names(Kinds::TASKS) {
        sub_types.push(TASK_SUB_TYPE.to_string());
    }
    match (plain.is_empty(), sub_types.is_empty()) {
        (false, false) => Err(SearchError::TypesDontCombine),
        (false, true) => {
            let file_types = searchable_file_types(&plain);
            if !narrow_ids(&mut filters.document_filters.file_types, &file_types) {
                filters.should_include_documents = false;
            }
            // Drive's Markdown leaves out the documents it names by sub type.
            if plain.contains(&FileKind::Markdown) {
                for sub_type in [FileKind::Snippet, FileKind::Skill].map(FileKind::sub_type) {
                    conditions
                        .excluded_sub_types
                        .extend(sub_type.map(str::to_string));
                }
            }
            Ok(())
        }
        (true, _) => {
            if !narrow_ids(&mut filters.document_filters.sub_types, &sub_types) {
                filters.should_include_documents = false;
            }
            Ok(())
        }
    }
}

/// The file types `kinds` cover that search indexes, each `assoc:` group
/// expanded to its extensions.
fn searchable_file_types(kinds: &[FileKind]) -> Vec<String> {
    let mut file_types: Vec<String> = Vec::new();
    for file_type in kinds
        .iter()
        .flat_map(|kind| kind.file_types())
        .flat_map(|name| resolve_file_types(name))
        .filter(is_searchable_file_type)
    {
        let file_type = file_type.as_str().to_string();
        if !file_types.contains(&file_type) {
            file_types.push(file_type);
        }
    }
    file_types
}

/// The channel messages and call segments of `people`, as `from:` names them.
fn narrow_senders(filters: &mut SearchEntityFilters, people: &[String]) {
    if !narrow_ids(&mut filters.channel_filters.sender_ids, people) {
        filters.should_include_channels = false;
    }
    if !narrow_ids(&mut filters.call_filters.speaker_ids, people) {
        filters.should_include_call_records = false;
    }
}

/// The calendar events organized from one of `addresses`, as `from:` and
/// `author:` name them. An event has one organizer, so two such operators
/// keep only the addresses both name.
fn narrow_organizers(filters: &mut SearchEntityFilters, addresses: &[String]) {
    if filters.should_include_calendar_events
        && !narrow_ids(&mut filters.calendar_event_filters.organizers, addresses)
    {
        filters.should_include_calendar_events = false;
    }
}

/// The group calendars whose events an organizer `me` also reaches when the
/// caller created them: Google names a group calendar as the organizer of
/// every event made on it, whoever made it. Only while every operator naming
/// an organizer names `me`, since an address or a person stands for that
/// address alone and an event has one organizer.
pub(in crate::api::search) fn own_organizer_calendars(
    read: &SearchOperators,
    named: &NamedIds,
    filters: &SearchEntityFilters,
) -> OrganizerCalendars {
    let mut organizers = read
        .groups
        .iter()
        .filter(|group| !group.exclude && group.names_organizer())
        .peekable();
    let every_one_names_me =
        organizers.peek().is_some() && organizers.all(|group| group.names_me());
    if !filters.should_include_calendar_events || !every_one_names_me {
        return OrganizerCalendars::default();
    }
    let own = named.own_organizers();
    OrganizerCalendars {
        calendars: own.group_calendars.clone(),
        creators: own.addresses.clone(),
    }
}

/// The mail a `from:` reaches: of one person, from that address, or a
/// sender that name names, as Mail's `from:` reads them (so a name finds
/// external senders too), or for `me` from one of the caller's own inboxes;
/// of `me` and addresses joined by `OR`, from any of them. After a minus,
/// the mail of each of its people is left out, as Mail's `-from:` leaves it
/// out. `from:me` beside `-from:me` searches no mail, as Mail's opposite
/// operators do.
fn apply_mail_sender(
    group: &Group,
    filters: &mut SearchEntityFilters,
    conditions: &mut TypedConditions,
) {
    if !group.exclude && group.joins_mail_senders() {
        conditions.mail_from.push(MailFrom {
            me: group.names_me(),
            addresses: group.addresses(),
        });
        return;
    }
    for value in &group.values {
        let text = match value {
            Value::Person(Person::Me) => {
                let from_me = !group.exclude;
                if conditions.from_me.is_some_and(|set| set != from_me) {
                    filters.should_include_emails = false;
                    conditions.from_me = None;
                } else {
                    conditions.from_me = Some(from_me);
                }
                continue;
            }
            Value::Person(Person::User(user_id)) => user_address(user_id).to_string(),
            Value::Person(Person::Named(name)) => name.clone(),
            _ => continue,
        };
        filters.email_filters.text_matches.push(EmailTextMatch {
            part: EmailTextPart::From,
            text,
            exclude: group.exclude,
        });
    }
}

/// The tags a search requires: groups that must each hold, any one option
/// id of a group being enough.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(in crate::api::search) struct TagFilter {
    pub groups: Vec<Vec<String>>,
}

impl TagFilter {
    /// The request's own tags: any of `option_ids` is one group, and all of
    /// them (`match_all`) one group per id.
    pub(in crate::api::search) fn requested(option_ids: Vec<String>, match_all: bool) -> Self {
        let groups = if option_ids.is_empty() {
            Vec::new()
        } else if match_all {
            option_ids.into_iter().map(|id| vec![id]).collect()
        } else {
            vec![option_ids]
        };
        Self { groups }
    }

    /// Requires `group` too; a group already required changes nothing.
    fn require(&mut self, group: Vec<String>) {
        if !self.groups.contains(&group) {
            self.groups.push(group);
        }
    }
}

/// Applies the operators that name something by name, as `named` resolved
/// them for the caller: each `tag:` (or `tag:` values joined by `OR`) is a
/// group the request's own `tags` must also meet, by any of its option ids,
/// `inbox:` narrows the inboxes searched and `in:#` the channels and calls.
/// A person's name after `assignee:`, `author:` or `from:` stands for the
/// people it names, beside any `me` (`user_id`) or address the same
/// operator gives: assignees come back as a property filter, authors narrow
/// the documents' owners, and senders the channel messages and call
/// segments. A `from:` or `author:` with `me` or a name narrows calendar
/// events to those organized from the caller's own inbox addresses or the
/// people's addresses ([`own_organizer_calendars`] adds the events the caller
/// made on their group calendars). A name that reaches nothing leaves out the kinds its
/// operator narrows, as a `label:` naming nothing does, so no kind the
/// operators kept can match; mail keeps Mail's own match of a sender's name.
pub(in crate::api::search) fn apply_names(
    read: &SearchOperators,
    named: &NamedIds,
    filters: &mut SearchEntityFilters,
    mut tags: TagFilter,
    user_id: &str,
) -> (TagFilter, Vec<PropertyFilterArg>) {
    let mut property_filters = Vec::new();
    for group in read
        .groups
        .iter()
        .filter(|group| !group.exclude && group.names_people())
    {
        let mut people = group.user_ids(user_id);
        for id in group.person_names().flat_map(|name| named.people(name)) {
            if !people.contains(id) {
                people.push(id.clone());
            }
        }
        // Agents are never assignees: names naming no person but an agent
        // find that agent's tasks through their Agent field.
        let agents = if people.is_empty() {
            named_agents(group.person_names(), named)
        } else {
            Vec::new()
        };
        match group.name {
            Name::Assignee if !agents.is_empty() => {
                property_filters.push(property_filter(SystemPropertyKey::AGENT_UUID, agents))
            }
            Name::Assignee if people.is_empty() => filters.should_include_documents = false,
            Name::Assignee => {
                property_filters.push(property_filter(SystemPropertyKey::ASSIGNEES_UUID, people))
            }
            Name::Author => {
                if !narrow_ids(&mut filters.document_filters.owners, &people) {
                    filters.should_include_documents = false;
                }
            }
            Name::From => narrow_senders(filters, &people),
            _ => {}
        }
    }

    for group in read
        .groups
        .iter()
        .filter(|group| !group.exclude && group.names_organizer() && group.organizers_resolve())
    {
        let mut organizers = group.addresses();
        let own = if group.names_me() {
            named.own_organizers().addresses.as_slice()
        } else {
            &[]
        };
        let people = group
            .person_names()
            .flat_map(|name| named.people(name))
            .map(|id| user_address(id));
        for address in own.iter().map(String::as_str).chain(people) {
            if !organizers.iter().any(|known| known == address) {
                organizers.push(address.to_string());
            }
        }
        narrow_organizers(filters, &organizers);
    }

    for group in read.groups_named(Name::Agent) {
        let agents = named_agents(group.names(), named);
        if agents.is_empty() {
            filters.should_include_documents = false;
        } else {
            property_filters.push(property_filter(SystemPropertyKey::AGENT_UUID, agents));
        }
    }

    for group in read.groups_named(Name::Tag) {
        let mut ids: Vec<String> = Vec::new();
        for id in group.names().flat_map(|name| named.tag(name)) {
            let id = id.to_string();
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.is_empty() {
            leave_out_everything(filters);
            return (tags, property_filters);
        }
        tags.require(ids);
    }

    for group in read.groups_named(Name::Inbox) {
        let link_ids: Vec<String> = group
            .names()
            .flat_map(|address| named.inbox(address))
            .map(Uuid::to_string)
            .collect();
        if link_ids.is_empty() || !narrow_ids(&mut filters.email_filters.link_ids, &link_ids) {
            filters.should_include_emails = false;
        }
    }

    for group in read.groups_named(Name::Channel) {
        let channel_ids: Vec<String> = group
            .names()
            .flat_map(|name| named.channel(name))
            .map(Uuid::to_string)
            .collect();
        if channel_ids.is_empty()
            || !narrow_ids(&mut filters.channel_filters.channel_ids, &channel_ids)
        {
            filters.should_include_channels = false;
        }
        if channel_ids.is_empty()
            || !narrow_ids(&mut filters.call_filters.channel_ids, &channel_ids)
        {
            filters.should_include_call_records = false;
        }
    }

    (tags, property_filters)
}

/// Adds to `left_out` what a `-from:`, `-author:` or `-assignee:` names once
/// `named` resolved it: the people a name names, and for an organizer `me`
/// the caller's own inbox addresses and the events they made on their group
/// calendars ([`own_organizer_calendars`] names them for `from:me`). A name
/// that names nobody leaves out nothing.
pub(in crate::api::search) fn leave_out_names(
    read: &SearchOperators,
    named: &NamedIds,
    left_out: &mut LeftOut,
) {
    for group in read.groups.iter().filter(|group| group.exclude) {
        let people: Vec<&str> = group
            .person_names()
            .flat_map(|name| named.people(name))
            .map(String::as_str)
            .collect();
        match group.name {
            Name::From => add_once(&mut left_out.senders, people.iter().copied()),
            Name::Author => add_once(&mut left_out.owners, people.iter().copied()),
            Name::Assignee => add_once(&mut left_out.assignees, people.iter().copied()),
            _ => {}
        }
        if !group.names_organizer() {
            continue;
        }
        add_once(
            &mut left_out.organizers,
            people.iter().map(|id| user_address(id)),
        );
        if group.names_me() {
            let own = named.own_organizers();
            add_once(
                &mut left_out.organizers,
                own.addresses.iter().map(String::as_str),
            );
            add_once(
                &mut left_out.organizer_calendars.calendars,
                own.group_calendars.iter().map(String::as_str),
            );
            add_once(
                &mut left_out.organizer_calendars.creators,
                own.addresses.iter().map(String::as_str),
            );
        }
    }
}

/// Whether `filters` still reach a kind whose search needs a word to
/// match: every kind but email, which its operators can search alone,
/// channels and calls when `lists_senders`, since a sender lists what they
/// sent or said there, and calendar events when `lists_organizers`, since an
/// organizer lists the events they organized.
pub(in crate::api::search) fn reaches_beyond_email(
    filters: &SearchEntityFilters,
    include_crm: bool,
    lists_senders: bool,
    lists_organizers: bool,
) -> bool {
    include_crm
        || filters.should_include_agent_sessions
        || filters.should_include_documents
        || filters.should_include_chats
        || (filters.should_include_channels && !lists_senders)
        || filters.should_include_projects
        || (filters.should_include_call_records && !lists_senders)
        || (filters.should_include_calendar_events && !lists_organizers)
}
