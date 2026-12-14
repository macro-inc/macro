use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

use agent_session_core::search::AgentSessionSearchMetadata;
use item_filters::{CalendarEventFilters, CallFilters, ChatFilters, DocumentFilters};
use macro_user_id::user_id::MacroUserIdStr;
use opensearch_types::search::unified::UnifiedChatSearchArgs;
use rate_limit_core::{RateLimitKey, TokenBucketConfig, TokenBucketPort, TokenBucketResult};
use search_cursor_types::SearchMethodCursor;

use crate::access::{CalendarScope, CallScope, ItemAllowlist, SearchInbox};
use crate::email_search::{SharedThread, TagOption, ThreadSet, ThreadStates};
use crate::names::ChannelNamesRead;
use crate::search_lanes::{LanePolicy, SearchActor};
use crate::unified_page::SourcePage;

/// A store that must not be read: the search below reaches no source.
struct Unread;

impl AccessFacts for Unread {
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

impl NameIndex for Unread {
    type Error = ();

    async fn chat_names(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &UnifiedChatSearchArgs,
        _: NameMatch<'_>,
        _: u32,
        _: Option<SearchMethodCursor>,
    ) -> Result<SourcePage, ()> {
        unreachable!("chat names are not read")
    }

    async fn channel_names(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &ChannelFilters,
        _: NameMatch<'_>,
        _: bool,
        _: u32,
        _: Option<SearchMethodCursor>,
    ) -> Result<ChannelNamesRead, ()> {
        unreachable!("channel names are not read")
    }
}

impl ContentIndex for Unread {
    type Error = ();

    async fn search_unified(
        &self,
        _: UnifiedSearchArgs,
    ) -> Result<(Vec<SearchHit>, SearchCursorOption), ()> {
        unreachable!("no index is searched")
    }
}

impl EmailSearchSource for Unread {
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

impl AgentSessionSearchSource for Unread {
    async fn accessible(
        &self,
        _: &MacroUserId<Lowercase<'_>>,
        _: &[Uuid],
    ) -> Result<Vec<AgentSessionSearchMetadata>, Report> {
        unreachable!("agent sessions are left out")
    }
}

impl TokenBucketPort for Unread {
    async fn take(
        &self,
        _: RateLimitKey,
        _: TokenBucketConfig,
    ) -> Result<TokenBucketResult, Report> {
        unreachable!("the allowance is not drawn")
    }
}

#[async_trait::async_trait]
impl TermMatchingRollout for Unread {
    async fn dynamic_enabled_for(&self, _: MacroUserIdStr<'_>) -> bool {
        unreachable!("the rollout is not read")
    }
}

/// A caller's team, counting how often its membership is read.
struct Team {
    reads: AtomicUsize,
}

impl CrmSearch for Team {
    type Access = &'static str;
    type Error = ();

    async fn team_access(&self) -> Result<Option<&'static str>, ()> {
        self.reads.fetch_add(1, Ordering::SeqCst);
        Ok(Some("team receipt"))
    }

    async fn company_names(
        &self,
        _: &&'static str,
        _: &CrmCompanyFilters,
        _: NameMatch<'_>,
        _: u32,
        _: Option<SearchMethodCursor>,
    ) -> Result<SourcePage, ()> {
        unreachable!("a content search reads no company names")
    }
}

/// Sources whose names are already resolved.
struct Resolved(ResolvedSources);

impl TurnInputs for Resolved {
    type Error = ();

    async fn resolve(self) -> Result<ResolvedSources, ()> {
        Ok(self.0)
    }
}

fn search(crm: bool) -> UnifiedSearch<Resolved> {
    UnifiedSearch {
        caller: SearchCaller::new("macro|user@example.com", SearchActor::App),
        draws_allowance: false,
        search_on: SearchOn::Content,
        query: "plan".to_string(),
        channel_query: "plan".to_string(),
        terms: vec!["plan".to_string()],
        excluded_terms: Vec::new(),
        match_type: "partial".to_string(),
        exact_match: false,
        collapse: false,
        page_size: 10,
        cursor: None,
        term_matching: DocumentTermMatching::All,
        property_filters: Vec::new(),
        excluded_sub_types: Vec::new(),
        names_senders: false,
        query_time_millis: None,
        sources: Resolved(ResolvedSources {
            tag_groups: Vec::new(),
            property_filters: Vec::new(),
            sources: RequestedSources {
                documents: false,
                document_filters: DocumentFilters::default(),
                channels: false,
                channel_filters: ChannelFilters::default(),
                chats: false,
                chat_filters: ChatFilters::default(),
                emails: false,
                email_filters: EmailFilters::default(),
                projects: false,
                project_filters: ProjectFilters::default(),
                call_records: false,
                call_filters: CallFilters::default(),
                calendar_events: false,
                calendar_event_filters: CalendarEventFilters::default(),
                agent_sessions: false,
                agent_session_ids: Vec::new(),
                agent_session_owners: Vec::new(),
                crm,
                crm_company_filters: CrmCompanyFilters::default(),
                from_me: None,
                mail_from: Vec::new(),
            },
            left_out: Default::default(),
            organizer_calendars: Default::default(),
        }),
    }
}

/// The team membership is read only for a caller that opts into CRM, and the
/// page carries it back; a search that reaches no source reads nothing else
/// and ends on its first page.
#[tokio::test]
async fn crm_access_is_read_only_for_a_caller_that_asks() {
    let viewer = MacroUserId::parse_from_str("macro|user@example.com")
        .unwrap()
        .lowercase();
    let lanes = SearchLanes::new(LanePolicy::DEFAULT);
    let team = Team {
        reads: AtomicUsize::new(0),
    };
    let service = UnifiedSearchService {
        lanes: &lanes,
        allowance: &Unread,
        term_matching: &Unread,
        calendar_search_enabled: true,
        access: Unread,
        names: Unread,
        crm: team,
        content: Unread,
        emails: EmailSearchService(Unread),
        agent_sessions: AgentSessionSearchService(Unread),
    };

    let without = service
        .search(&viewer, "macro|user@example.com", None, search(false))
        .await
        .unwrap();
    assert_eq!(service.crm.reads.load(Ordering::SeqCst), 0);
    assert!(without.crm_access.is_none());
    assert!(without.hits.is_empty() && without.next_cursor.is_none());

    let with = service
        .search(&viewer, "macro|user@example.com", None, search(true))
        .await
        .unwrap();
    assert_eq!(service.crm.reads.load(Ordering::SeqCst), 1);
    assert_eq!(with.crm_access, Some("team receipt"));
    assert!(with.hits.is_empty() && with.next_cursor.is_none());
}
