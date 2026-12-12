//! What each content source of a unified search may reach for the caller,
//! turned into the arguments of its index query.
//!
//! The facts (which items the caller can access, which inboxes they read) are
//! read through [`AccessFacts`]; which sources run, how a filter narrows a
//! source and how its query is shaped is decided here.

use item_filters::{
    CalendarEventFilters, CallFilters, ChannelFilters, ChatFilters, DocumentFilters, EmailFilters,
    EmailTextMatch, EmailTextPart, ProjectFilters,
};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use messages_core::models::SimpleMention;
use opensearch_types::search::calendar_events::OrganizerCalendars;
use opensearch_types::search::emails::{
    EmailLabelCondition, EmailSenderCondition, EmailTextCondition, EmailTextFields,
};
use opensearch_types::search::unified::{
    UnifiedCalendarEventSearchArgs, UnifiedCallRecordSearchArgs, UnifiedChannelMessageSearchArgs,
    UnifiedChatSearchArgs, UnifiedDocumentSearchArgs, UnifiedEmailSearchArgs,
    UnifiedProjectSearchArgs,
};
use rootcause::Report;
use uuid::Uuid;

#[cfg(test)]
mod test;

use crate::email_search::{
    EmailScope, EmailSearchService, EmailSearchSource, SetPath, ThreadSet, ThreadStates,
    ViewerInboxes,
};
use crate::set_windows::SetWindowSearch;

/// The items of one kind a search may reach.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemAllowlist {
    /// The accessible items the filters named, or every accessible item.
    pub ids: Vec<String>,
    /// The search is limited to `ids`; when false, `ids` does not bound it.
    pub ids_only: bool,
}

/// The calls a search may reach.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CallScope {
    pub call_ids: Vec<String>,
    pub channel_ids: Vec<String>,
}

/// The calendar events a search may reach.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CalendarScope {
    pub calendar_event_ids: Vec<String>,
    /// Every inbox link the caller can read.
    pub link_ids: Vec<String>,
    pub ids_only: bool,
}

/// An inbox the caller searches: their own, a connected one, or one
/// delegated to them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchInbox {
    /// The inbox, by link: mail matches by the inbox holding it.
    pub link_id: Uuid,
    /// The inbox is being disconnected: its documents stay until its rows are
    /// purged, but its mail stops matching at once.
    pub deleting: bool,
}

/// What the caller may reach in each content source, read where access is
/// recorded.
pub trait AccessFacts: Send + Sync {
    /// Why a read failed.
    type Error: Send;

    /// Accessible documents, narrowed by `filters`.
    fn documents(
        &self,
        user_id: &str,
        filters: &DocumentFilters,
    ) -> impl Future<Output = Result<ItemAllowlist, Self::Error>> + Send;

    /// Accessible chats, narrowed by `filters`.
    fn chats(
        &self,
        user_id: &str,
        filters: &ChatFilters,
    ) -> impl Future<Output = Result<ItemAllowlist, Self::Error>> + Send;

    /// Accessible projects, narrowed by `filters`.
    fn projects(
        &self,
        user_id: &str,
        filters: &ProjectFilters,
    ) -> impl Future<Output = Result<ItemAllowlist, Self::Error>> + Send;

    /// The channels the caller is in, narrowed by `filters`.
    fn channels(
        &self,
        user_id: &str,
        organization_id: Option<i32>,
        filters: &ChannelFilters,
    ) -> impl Future<Output = Result<Vec<Uuid>, Self::Error>> + Send;

    /// Accessible calls, narrowed by `filters`.
    fn calls(
        &self,
        user_id: &str,
        filters: &CallFilters,
    ) -> impl Future<Output = Result<CallScope, Self::Error>> + Send;

    /// The calendar events the request searches, narrowed by `filters`.
    fn calendar_events(
        &self,
        user_id: &str,
        filters: &CalendarEventFilters,
    ) -> impl Future<Output = Result<CalendarScope, Self::Error>> + Send;

    /// Every inbox the caller searches.
    fn search_inboxes(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<SearchInbox>, Self::Error>> + Send;

    /// The addresses of the inboxes the caller owns, not those delegated to
    /// them: where `from:me` mail comes from.
    fn own_inbox_addresses(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
    ) -> impl Future<Output = Result<Vec<String>, Self::Error>> + Send;
}

/// Why the sources' arguments could not be resolved.
#[derive(Debug)]
pub enum ResolveError<FactsError> {
    /// A fact could not be read.
    Facts(FactsError),
    /// The email threads the filters reach could not be resolved.
    EmailScope(Report),
}

/// What an email search sends to the index, and the thread states each
/// page's email hits are then checked against.
#[derive(Debug, Default)]
pub struct EmailSearch {
    pub args: UnifiedEmailSearchArgs,
    pub hit_states: ThreadStates,
    pub shared_capped: bool,
    pub project_capped: bool,
    pub set_paths: Vec<(ThreadSet, SetPath)>,
    /// The one thread set read a window at a time.
    pub set_window: Option<SetWindowSearch>,
}

/// Each source's filters from the request.
pub struct SourceFilters<'a> {
    pub documents: &'a DocumentFilters,
    pub channels: &'a ChannelFilters,
    pub chats: &'a ChatFilters,
    pub emails: &'a EmailFilters,
    pub projects: &'a ProjectFilters,
    pub calls: &'a CallFilters,
    pub calendar_events: &'a CalendarEventFilters,
    /// `from:me` (true) or `-from:me` (false): mail from one of the
    /// caller's own inboxes, or from none of them.
    pub from_me: Option<bool>,
    /// Each `from:` joined by `OR`: mail from one of each one's senders.
    pub mail_from: &'a [MailFrom],
    /// The calendars whose events an organizer `me` reaches when the caller
    /// made them.
    pub organizer_calendars: &'a OrganizerCalendars,
}

/// Which sources a search reaches. A source left out reads nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct SourceInclusion {
    pub documents: bool,
    pub channel_messages: bool,
    pub chats: bool,
    pub emails: bool,
    pub projects: bool,
    pub calls: bool,
    pub calendar_events: bool,
}

/// Each source's index arguments, before terms, tags and modes are set.
#[derive(Debug, Default)]
pub struct SourceArgs {
    pub documents: UnifiedDocumentSearchArgs,
    pub channel_messages: UnifiedChannelMessageSearchArgs,
    pub chats: UnifiedChatSearchArgs,
    /// `None` when emails are left out or no thread can match.
    pub emails: Option<EmailSearch>,
    pub projects: UnifiedProjectSearchArgs,
    pub calls: UnifiedCallRecordSearchArgs,
    pub calendar_events: UnifiedCalendarEventSearchArgs,
}

/// Resolve every included source's arguments at once.
pub async fn resolve_source_args<Facts: AccessFacts, Source: EmailSearchSource>(
    facts: &Facts,
    email_search: &EmailSearchService<Source>,
    user_id: &MacroUserId<Lowercase<'_>>,
    organization_id: Option<i32>,
    filters: SourceFilters<'_>,
    include: SourceInclusion,
) -> Result<SourceArgs, ResolveError<Facts::Error>> {
    let user = user_id.as_ref();
    let (documents, channel_messages, chats, emails, projects, calls, calendar_events) = tokio::try_join!(
        document_args(facts, user, filters.documents, include.documents),
        channel_message_args(
            facts,
            user,
            organization_id,
            filters.channels,
            include.channel_messages
        ),
        chat_args(facts, user, filters.chats, include.chats),
        email_search_args(
            facts,
            email_search,
            user_id,
            filters.emails,
            include.emails,
            filters.from_me,
            filters.mail_from,
        ),
        project_args(facts, user, filters.projects, include.projects),
        call_args(facts, user, filters.calls, include.calls),
        calendar_event_args(
            facts,
            user,
            filters.calendar_events,
            filters.organizer_calendars,
            include.calendar_events
        ),
    )?;
    Ok(SourceArgs {
        documents,
        channel_messages,
        chats,
        emails,
        projects,
        calls,
        calendar_events,
    })
}

async fn document_args<Facts: AccessFacts>(
    facts: &Facts,
    user_id: &str,
    filters: &DocumentFilters,
    include: bool,
) -> Result<UnifiedDocumentSearchArgs, ResolveError<Facts::Error>> {
    if !include {
        return Ok(UnifiedDocumentSearchArgs::default());
    }
    let allowed = facts
        .documents(user_id, filters)
        .await
        .map_err(ResolveError::Facts)?;
    Ok(UnifiedDocumentSearchArgs {
        document_ids: allowed.ids,
        ids_only: allowed.ids_only,
        sub_types: filters.sub_types.clone(),
        is_email_attachment: filters.is_email_attachment,
        ..Default::default()
    })
}

async fn channel_message_args<Facts: AccessFacts>(
    facts: &Facts,
    user_id: &str,
    organization_id: Option<i32>,
    filters: &ChannelFilters,
    include: bool,
) -> Result<UnifiedChannelMessageSearchArgs, ResolveError<Facts::Error>> {
    if !include {
        return Ok(UnifiedChannelMessageSearchArgs::default());
    }
    let channel_ids = facts
        .channels(user_id, organization_id, filters)
        .await
        .map_err(ResolveError::Facts)?;
    Ok(UnifiedChannelMessageSearchArgs {
        channel_ids: channel_ids.iter().map(Uuid::to_string).collect(),
        thread_ids: filters.thread_ids.clone(),
        mentions: filters
            .mentions
            .iter()
            .map(|mention| {
                SimpleMention {
                    entity_type: "user".to_string(),
                    entity_id: mention.clone(),
                }
                .to_string()
            })
            .collect(),
        sender_ids: filters.sender_ids.clone(),
        ..Default::default()
    })
}

async fn chat_args<Facts: AccessFacts>(
    facts: &Facts,
    user_id: &str,
    filters: &ChatFilters,
    include: bool,
) -> Result<UnifiedChatSearchArgs, ResolveError<Facts::Error>> {
    if !include {
        return Ok(UnifiedChatSearchArgs::default());
    }
    let allowed = facts
        .chats(user_id, filters)
        .await
        .map_err(ResolveError::Facts)?;
    Ok(UnifiedChatSearchArgs {
        chat_ids: allowed.ids,
        ids_only: allowed.ids_only,
        role: filters.role.clone(),
        ..Default::default()
    })
}

async fn project_args<Facts: AccessFacts>(
    facts: &Facts,
    user_id: &str,
    filters: &ProjectFilters,
    include: bool,
) -> Result<UnifiedProjectSearchArgs, ResolveError<Facts::Error>> {
    if !include {
        return Ok(UnifiedProjectSearchArgs::default());
    }
    let allowed = facts
        .projects(user_id, filters)
        .await
        .map_err(ResolveError::Facts)?;
    Ok(UnifiedProjectSearchArgs {
        project_ids: allowed.ids,
        ids_only: allowed.ids_only,
        ..Default::default()
    })
}

async fn call_args<Facts: AccessFacts>(
    facts: &Facts,
    user_id: &str,
    filters: &CallFilters,
    include: bool,
) -> Result<UnifiedCallRecordSearchArgs, ResolveError<Facts::Error>> {
    if !include {
        return Ok(UnifiedCallRecordSearchArgs::default());
    }
    let scope = facts
        .calls(user_id, filters)
        .await
        .map_err(ResolveError::Facts)?;
    Ok(UnifiedCallRecordSearchArgs {
        call_ids: scope.call_ids,
        channel_ids: scope.channel_ids,
        speaker_ids: filters.speaker_ids.clone(),
        ids_only: true,
        ..Default::default()
    })
}

async fn calendar_event_args<Facts: AccessFacts>(
    facts: &Facts,
    user_id: &str,
    filters: &CalendarEventFilters,
    organizer_calendars: &OrganizerCalendars,
    include: bool,
) -> Result<UnifiedCalendarEventSearchArgs, ResolveError<Facts::Error>> {
    if !include {
        return Ok(UnifiedCalendarEventSearchArgs::default());
    }
    let scope = facts
        .calendar_events(user_id, filters)
        .await
        .map_err(ResolveError::Facts)?;
    Ok(UnifiedCalendarEventSearchArgs {
        calendar_event_ids: scope.calendar_event_ids,
        link_ids: scope.link_ids,
        ids_only: scope.ids_only,
        statuses: filters.statuses.clone(),
        organizer_emails: filters.organizers.clone(),
        organizer_calendars: organizer_calendars.clone(),
        attendee_emails: filters.attendees.clone(),
        ..Default::default()
    })
}

fn text_condition(text_match: &EmailTextMatch) -> EmailTextCondition {
    EmailTextCondition {
        fields: match text_match.part {
            EmailTextPart::Any => EmailTextFields::Any,
            EmailTextPart::Subject => EmailTextFields::Subject,
            EmailTextPart::From => EmailTextFields::From,
            EmailTextPart::To => EmailTextFields::To,
            EmailTextPart::Cc => EmailTextFields::Cc,
            EmailTextPart::Bcc => EmailTextFields::Bcc,
        },
        text: text_match.text.clone(),
        exclude: text_match.exclude,
    }
}

/// Who the mail searched may be from.
#[derive(Debug, PartialEq, Eq)]
pub enum MailSenders {
    /// Any sender.
    Anyone,
    /// Only, or none of, these senders.
    Only(EmailSenderCondition),
    /// `from:me` from a caller who owns no inbox.
    Nobody,
}

/// The senders of one `from:` joined by `OR`, any of whom mail meets it
/// from: the caller's own inboxes when `me`, and `addresses`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailFrom {
    /// The caller's own inboxes count as senders.
    pub me: bool,
    /// The other senders, by address.
    pub addresses: Vec<String>,
}

/// What `from:me` (true) or `-from:me` (false) asks of the mail searched,
/// given the addresses of the caller's own inboxes, and beside it each
/// `from:` joined by `OR` (`joined`): mail from one of each one's senders,
/// the caller's own inboxes standing in for `me`, from one of the caller's
/// own inboxes too after `from:me`, and from none of them after `-from:me`.
pub fn mail_senders(
    from_me: Option<bool>,
    addresses: Vec<String>,
    joined: &[MailFrom],
) -> MailSenders {
    if !joined.is_empty() {
        let names = |senders: &[String], sender: &str| {
            senders
                .iter()
                .any(|known| known.eq_ignore_ascii_case(sender))
        };
        let mut kept: Option<Vec<String>> = None;
        for from in joined {
            let mine = if from.me { addresses.as_slice() } else { &[] };
            let mut named: Vec<String> = Vec::new();
            for sender in mine.iter().chain(&from.addresses) {
                if !names(&named, sender) {
                    named.push(sender.clone());
                }
            }
            kept = Some(match kept {
                None => named,
                Some(kept) => kept
                    .into_iter()
                    .filter(|sender| names(&named, sender))
                    .collect(),
            });
        }
        let mut senders = kept.unwrap_or_default();
        match from_me {
            Some(true) => senders.retain(|sender| names(&addresses, sender)),
            Some(false) => senders.retain(|sender| !names(&addresses, sender)),
            None => {}
        }
        return if senders.is_empty() {
            MailSenders::Nobody
        } else {
            MailSenders::Only(EmailSenderCondition {
                addresses: senders,
                exclude: false,
            })
        };
    }
    match from_me {
        None => MailSenders::Anyone,
        Some(true) if addresses.is_empty() => MailSenders::Nobody,
        Some(_) if addresses.is_empty() => MailSenders::Anyone,
        Some(from_me) => MailSenders::Only(EmailSenderCondition {
            addresses,
            exclude: !from_me,
        }),
    }
}

/// Resolves the email threads `filters` reach for the caller, or `None` when
/// emails are left out or no thread can match. `from_me` asks for mail from
/// one of the caller's own inboxes (true) or from none of them (false), and
/// `joined` for mail from one of the senders of each `from:` joined by `OR`.
async fn email_search_args<Facts: AccessFacts, Source: EmailSearchSource>(
    facts: &Facts,
    email_search: &EmailSearchService<Source>,
    user_id: &MacroUserId<Lowercase<'_>>,
    filters: &EmailFilters,
    include: bool,
    from_me: Option<bool>,
    joined: &[MailFrom],
) -> Result<Option<EmailSearch>, ResolveError<Facts::Error>> {
    if !include {
        return Ok(None);
    }
    let (inboxes, own_addresses) = tokio::try_join!(
        async {
            facts
                .search_inboxes(user_id)
                .await
                .map_err(ResolveError::Facts)
        },
        async {
            if from_me.is_some() || joined.iter().any(|from| from.me) {
                facts
                    .own_inbox_addresses(user_id)
                    .await
                    .map_err(ResolveError::Facts)
            } else {
                Ok(Vec::new())
            }
        },
    )?;
    let sender_condition = match mail_senders(from_me, own_addresses, joined) {
        MailSenders::Nobody => return Ok(None),
        MailSenders::Anyone => None,
        MailSenders::Only(condition) => Some(condition),
    };
    // A mailbox being disconnected keeps its documents until its rows are
    // purged, which can take hours; its mail stops matching from the start.
    let disconnecting: Vec<String> = inboxes
        .iter()
        .filter(|inbox| inbox.deleting)
        .map(|inbox| inbox.link_id.to_string())
        .collect();
    let viewer = ViewerInboxes {
        link_ids: inboxes.iter().map(|inbox| inbox.link_id).collect(),
    };

    let scope = email_search
        .scope(user_id, filters, &viewer)
        .await
        .map_err(ResolveError::EmailScope)?;
    let EmailScope::Threads(threads) = scope else {
        return Ok(None);
    };
    let threads = *threads;

    Ok(Some(EmailSearch {
        args: UnifiedEmailSearchArgs {
            inbox_link_ids: threads.inbox_link_ids.iter().map(Uuid::to_string).collect(),
            thread_ids: threads.thread_ids.iter().map(Uuid::to_string).collect(),
            ids_only: threads.ids_only,
            required_thread_ids: threads
                .required_thread_ids
                .iter()
                .map(Uuid::to_string)
                .collect(),
            sender: filters.senders.clone(),
            cc: filters.cc.clone(),
            bcc: filters.bcc.clone(),
            recipients: filters.recipients.clone(),
            link_ids: filters.link_ids.clone(),
            exclude_link_ids: disconnecting,
            label_link_ids: inboxes
                .iter()
                .map(|inbox| inbox.link_id.to_string())
                .collect(),
            include_labels: filters.include_labels.clone(),
            exclude_labels: filters.exclude_labels.clone(),
            importance: filters.importance,
            text_conditions: filters.text_matches.iter().map(text_condition).collect(),
            label_conditions: threads
                .label_conditions
                .into_iter()
                .map(|condition| EmailLabelCondition {
                    labels: condition.labels,
                    tag_option_ids: condition
                        .tag_option_ids
                        .iter()
                        .map(Uuid::to_string)
                        .collect(),
                    exclude: condition.exclude,
                })
                .collect(),
            exclude_thread_ids: threads
                .excluded_thread_ids
                .iter()
                .map(Uuid::to_string)
                .collect(),
            sent_after_millis: filters.sent_after.map(|after| after.timestamp_millis()),
            sent_before_millis: filters.sent_before.map(|before| before.timestamp_millis()),
            sender_condition,
            ..Default::default()
        },
        hit_states: threads.hit_states,
        shared_capped: threads.shared_capped,
        project_capped: threads.project_capped,
        set_paths: threads.set_paths,
        set_window: threads.set_window,
    }))
}
