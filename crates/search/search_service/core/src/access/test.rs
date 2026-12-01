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

#[test]
fn from_me_asks_for_mail_from_the_callers_own_inboxes() {
    let own = vec!["ana@example.com".to_string(), "ana@example.org".to_string()];

    assert_eq!(mail_senders(None, Vec::new()), MailSenders::Anyone);
    assert_eq!(
        mail_senders(Some(true), own.clone()),
        MailSenders::Only(EmailSenderCondition {
            addresses: own.clone(),
            exclude: false,
        })
    );
    assert_eq!(
        mail_senders(Some(false), own.clone()),
        MailSenders::Only(EmailSenderCondition {
            addresses: own,
            exclude: true,
        })
    );
    assert_eq!(
        mail_senders(Some(true), Vec::new()),
        MailSenders::Nobody,
        "a caller who owns no inbox sent no mail"
    );
    assert_eq!(mail_senders(Some(false), Vec::new()), MailSenders::Anyone);
}
