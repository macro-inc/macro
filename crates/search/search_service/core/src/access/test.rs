use super::*;
use std::collections::HashSet;

use crate::email_search::{SharedThread, TagOption, ThreadSet};

/// Facts for a caller in one channel; every other read fails the test.
struct OneChannel(Uuid);

impl AccessFacts for OneChannel {
    type Error = ();

    async fn documents(&self, _: &str, _: &DocumentFilters) -> Result<ItemAllowlist, ()> {
        unreachable!("documents are left out")
    }

    async fn chats(&self, _: &str, _: &ChatFilters) -> Result<ItemAllowlist, ()> {
        unreachable!("chats are left out")
    }

    async fn projects(&self, _: &str, _: &ProjectFilters) -> Result<ItemAllowlist, ()> {
        unreachable!("projects are left out")
    }

    async fn channels(&self, _: &str, _: Option<i32>, _: &ChannelFilters) -> Result<Vec<Uuid>, ()> {
        Ok(vec![self.0])
    }

    async fn calls(&self, _: &str, _: &CallFilters) -> Result<CallScope, ()> {
        unreachable!("calls are left out")
    }

    async fn calendar_events(
        &self,
        _: &str,
        _: &CalendarEventFilters,
    ) -> Result<CalendarScope, ()> {
        unreachable!("calendar events are left out")
    }

    async fn search_inboxes(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<SearchInbox>, ()> {
        unreachable!("emails are left out")
    }

    async fn own_inbox_addresses(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<String>, ()> {
        unreachable!("emails are left out")
    }
}

/// No thread is ever read: emails are left out.
struct NoThreads;

impl EmailSearchSource for NoThreads {
    async fn shared_threads(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &[Uuid],
        _: &[Uuid],
        _: usize,
    ) -> Result<Vec<SharedThread>, Report> {
        unreachable!()
    }

    async fn project_threads(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &[Uuid],
        _: &[String],
        _: &[Uuid],
        _: bool,
        _: bool,
        _: usize,
    ) -> Result<Vec<SharedThread>, Report> {
        unreachable!()
    }

    async fn project_shared_threads(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<Vec<SharedThread>, Report> {
        unreachable!()
    }

    async fn set_window(
        &self,
        _: &[Uuid],
        _: crate::set_windows::WindowedSet,
        _: Option<chrono::DateTime<chrono::Utc>>,
        _: Option<usize>,
        _: usize,
    ) -> Result<crate::email_search::SetWindowRead, Report> {
        unreachable!("the scope reads no window")
    }

    async fn threads_in_set(
        &self,
        _: &[Uuid],
        _: ThreadSet,
        _: usize,
    ) -> Result<Vec<Uuid>, Report> {
        unreachable!()
    }

    async fn threads_in_states(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &[Uuid],
        _: &ThreadStates,
    ) -> Result<HashSet<Uuid>, Report> {
        unreachable!()
    }

    async fn favorite_threads(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: usize,
    ) -> Result<Vec<Uuid>, Report> {
        unreachable!()
    }

    async fn tag_options(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<TagOption>, Report> {
        unreachable!()
    }

    async fn inbox_labels(&self, _: &[Uuid]) -> Result<Vec<String>, Report> {
        unreachable!()
    }

    async fn received_from(
        &self,
        _: &crate::sender_narrowing::SenderSearch,
        _: Option<chrono::DateTime<chrono::Utc>>,
        _: usize,
    ) -> Result<crate::email_search::ReceivedMail, Report> {
        unreachable!("no sender's mail is narrowed")
    }

    async fn own_mail_threads(
        &self,
        _: &crate::sender_narrowing::SenderSearch,
        _: chrono::DateTime<chrono::Utc>,
        _: Option<chrono::DateTime<chrono::Utc>>,
        _: usize,
    ) -> Result<Option<Vec<Uuid>>, Report> {
        unreachable!("no sender's mail is narrowed")
    }

    async fn thread_senders(
        &self,
        _: &[Uuid],
    ) -> Result<email_contacts_core::reads::ThreadContactsMap, Report> {
        unreachable!()
    }

    async fn message_senders(
        &self,
        _: &[Uuid],
        _: &[Uuid],
    ) -> Result<
        std::collections::HashMap<Uuid, email_types::service::message::MessageSenderInfo>,
        Report,
    > {
        unreachable!()
    }
}

/// Only the included sources read their facts, and the channel messages
/// query names the caller's channels and matches mentions as user mentions.
#[tokio::test]
async fn only_included_sources_read_their_facts() {
    let channel = Uuid::from_u128(0xC4A7);
    let viewer = MacroUserId::parse_from_str("macro|user@example.com")
        .unwrap()
        .lowercase();
    let channels = ChannelFilters {
        mentions: vec!["macro|friend@example.com".to_string()],
        ..Default::default()
    };

    let args = resolve_source_args(
        &OneChannel(channel),
        &EmailSearchService(NoThreads),
        &viewer,
        None,
        SourceFilters {
            documents: &DocumentFilters::default(),
            channels: &channels,
            chats: &ChatFilters::default(),
            emails: &EmailFilters::default(),
            projects: &ProjectFilters::default(),
            calls: &CallFilters::default(),
            calendar_events: &CalendarEventFilters::default(),
            from_me: None,
            mail_from: &[],
            organizer_calendars: &OrganizerCalendars::default(),
        },
        SourceInclusion {
            channel_messages: true,
            ..Default::default()
        },
    )
    .await
    .unwrap();

    assert_eq!(args.channel_messages.channel_ids, vec![channel.to_string()]);
    assert_eq!(
        args.channel_messages.mentions,
        vec!["user:macro|friend@example.com".to_string()]
    );
    assert!(args.emails.is_none());
    assert!(args.documents.document_ids.is_empty() && !args.documents.ids_only);
}

struct OneDocument;

impl AccessFacts for OneDocument {
    type Error = ();

    async fn documents(&self, _: &str, _: &DocumentFilters) -> Result<ItemAllowlist, ()> {
        Ok(ItemAllowlist {
            ids: vec!["d1".to_string()],
            ids_only: false,
        })
    }

    async fn chats(&self, _: &str, _: &ChatFilters) -> Result<ItemAllowlist, ()> {
        unreachable!("chats are left out")
    }

    async fn projects(&self, _: &str, _: &ProjectFilters) -> Result<ItemAllowlist, ()> {
        unreachable!("projects are left out")
    }

    async fn channels(&self, _: &str, _: Option<i32>, _: &ChannelFilters) -> Result<Vec<Uuid>, ()> {
        unreachable!("channels are left out")
    }

    async fn calls(&self, _: &str, _: &CallFilters) -> Result<CallScope, ()> {
        unreachable!("calls are left out")
    }

    async fn calendar_events(
        &self,
        _: &str,
        _: &CalendarEventFilters,
    ) -> Result<CalendarScope, ()> {
        unreachable!("calendar events are left out")
    }

    async fn search_inboxes(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<SearchInbox>, ()> {
        unreachable!("emails are left out")
    }

    async fn own_inbox_addresses(&self, _: &MacroUserId<Lowercase<'_>>) -> Result<Vec<String>, ()> {
        unreachable!("emails are left out")
    }
}

#[tokio::test]
async fn the_email_attachment_filter_reaches_the_document_search() {
    let viewer = MacroUserId::parse_from_str("macro|user@example.com")
        .unwrap()
        .lowercase();
    for expected in [Some(false), Some(true), None] {
        let documents = DocumentFilters {
            is_email_attachment: expected,
            ..Default::default()
        };
        let args = resolve_source_args(
            &OneDocument,
            &EmailSearchService(NoThreads),
            &viewer,
            None,
            SourceFilters {
                documents: &documents,
                channels: &ChannelFilters::default(),
                chats: &ChatFilters::default(),
                emails: &EmailFilters::default(),
                projects: &ProjectFilters::default(),
                calls: &CallFilters::default(),
                calendar_events: &CalendarEventFilters::default(),
                from_me: None,
                mail_from: &[],
                organizer_calendars: &OrganizerCalendars::default(),
            },
            SourceInclusion {
                documents: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(args.documents.document_ids, vec!["d1".to_string()]);
        assert!(!args.documents.ids_only);
        assert_eq!(args.documents.is_email_attachment, expected);
    }
}

#[test]
fn from_me_asks_for_mail_from_the_callers_own_inboxes() {
    let own = vec!["ana@example.com".to_string(), "ana@example.org".to_string()];

    assert_eq!(mail_senders(None, Vec::new(), &[]), MailSenders::Anyone);
    assert_eq!(
        mail_senders(Some(true), own.clone(), &[]),
        MailSenders::Only(EmailSenderCondition {
            addresses: own.clone(),
            exclude: false,
        })
    );
    assert_eq!(
        mail_senders(Some(false), own.clone(), &[]),
        MailSenders::Only(EmailSenderCondition {
            addresses: own,
            exclude: true,
        })
    );
    assert_eq!(
        mail_senders(Some(true), Vec::new(), &[]),
        MailSenders::Nobody,
        "a caller who owns no inbox sent no mail"
    );
    assert_eq!(
        mail_senders(Some(false), Vec::new(), &[]),
        MailSenders::Anyone
    );
}

fn joined(me: bool, addresses: &[&str]) -> MailFrom {
    MailFrom {
        me,
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
    }
}

fn only(addresses: &[&str]) -> MailSenders {
    MailSenders::Only(EmailSenderCondition {
        addresses: addresses
            .iter()
            .map(|address| address.to_string())
            .collect(),
        exclude: false,
    })
}

#[test]
fn senders_joined_by_or_ask_for_mail_from_any_of_them() {
    let own = vec!["ana@example.com".to_string(), "ana@example.org".to_string()];

    assert_eq!(
        mail_senders(None, own.clone(), &[joined(true, &["bo@example.com"])]),
        only(&["ana@example.com", "ana@example.org", "bo@example.com"]),
        "me or Bo"
    );
    assert_eq!(
        mail_senders(
            None,
            Vec::new(),
            &[joined(false, &["bo@example.com", "cy@example.com"])]
        ),
        only(&["bo@example.com", "cy@example.com"])
    );
    assert_eq!(
        mail_senders(None, Vec::new(), &[joined(true, &["bo@example.com"])]),
        only(&["bo@example.com"]),
        "a caller who owns no inbox still finds Bo's mail"
    );
    assert_eq!(
        mail_senders(None, own.clone(), &[joined(true, &["Ana@Example.com"])]),
        only(&["ana@example.com", "ana@example.org"]),
        "one of my own addresses is named once"
    );
}

#[test]
fn mails_own_from_me_keeps_the_joined_senders_that_are_mine_or_not() {
    let own = vec!["ana@example.com".to_string(), "ana@example.org".to_string()];
    let me_or_bo = [joined(true, &["bo@example.com"])];

    assert_eq!(
        mail_senders(Some(false), own.clone(), &me_or_bo),
        only(&["bo@example.com"]),
        "never my own mail after -from:me"
    );
    assert_eq!(
        mail_senders(Some(true), own.clone(), &me_or_bo),
        only(&["ana@example.com", "ana@example.org"]),
        "only my own mail after from:me"
    );
    assert_eq!(
        mail_senders(
            Some(true),
            own.clone(),
            &[joined(false, &["Ana@Example.org", "bo@example.com"])]
        ),
        only(&["Ana@Example.org"]),
        "my own address among them is me"
    );
    assert_eq!(
        mail_senders(
            Some(true),
            own.clone(),
            &[joined(false, &["bo@example.com"])]
        ),
        MailSenders::Nobody,
        "no mail is from me and from Bo"
    );
    assert_eq!(
        mail_senders(Some(false), own, &[joined(false, &["ana@example.org"])]),
        MailSenders::Nobody
    );
}

#[test]
fn every_from_joined_by_or_must_hold() {
    let own = vec!["ana@example.com".to_string(), "ana@example.org".to_string()];

    assert_eq!(
        mail_senders(
            None,
            own.clone(),
            &[
                joined(false, &["cy@example.com", "bo@example.com"]),
                joined(true, &["Bo@Example.com"]),
            ]
        ),
        only(&["bo@example.com"])
    );
    assert_eq!(
        mail_senders(
            None,
            own.clone(),
            &[
                joined(true, &["cy@example.com"]),
                joined(true, &["bo@example.com"])
            ]
        ),
        only(&["ana@example.com", "ana@example.org"])
    );
    assert_eq!(
        mail_senders(
            None,
            own.clone(),
            &[
                joined(true, &["cy@example.com"]),
                joined(false, &["ana@example.org", "bo@example.com"]),
            ]
        ),
        only(&["ana@example.org"]),
        "my own address in one is me in the other"
    );
    assert_eq!(
        mail_senders(
            None,
            own,
            &[
                joined(false, &["bo@example.com"]),
                joined(false, &["cy@example.com"])
            ]
        ),
        MailSenders::Nobody,
        "a message has one sender"
    );
}
