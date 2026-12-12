//! The name sources of a unified search: chat names, viewer-aware channel
//! names and CRM company names, each read where its names are stored rather
//! than from the content index.
//!
//! Which name sources run, and that an exhausted source reads nothing, is
//! decided here; the adapters only read a page of names.

use item_filters::{ChannelFilters, CrmCompanyFilters};
use macro_user_id::{lowercased::Lowercase, user_id::MacroUserId};
use opensearch_types::search::unified::UnifiedChatSearchArgs;
use search_cursor_types::{SearchCursorOption, SearchMethodCursor};

use crate::unified_page::SourcePage;

#[cfg(test)]
mod test;

/// What a name must match: the search's text, and none of the words and
/// phrases a minus left out.
#[derive(Debug, Clone, Copy)]
pub struct NameMatch<'a> {
    /// The text names are matched with.
    pub term: &'a str,
    /// Words and phrases no matching name may hold.
    pub excluded_terms: &'a [String],
}

/// A channel names read: a page, or the read running out of time.
pub enum ChannelNamesRead {
    /// The channels found, and where the next page starts.
    Page(SourcePage),
    /// The read ran past its time limit. The search goes on without channel
    /// names rather than failing: Cmd+K finds channels on the device.
    TimedOut,
}

/// How a unified search's channel names read ended, as its span records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, strum::IntoStaticStr)]
#[strum(serialize_all = "snake_case")]
pub enum ChannelNamesOutcome {
    /// It answered a page.
    Read,
    /// It ran out of time, and the page left channel names out.
    TimedOut,
}

/// Records on `span` how the channel names read ended.
pub fn record_channel_names_outcome(span: &tracing::Span, outcome: ChannelNamesOutcome) {
    span.record(
        "search.channel_names_outcome",
        <&'static str>::from(outcome),
    );
}

/// Chat and channel names the caller can see.
pub trait NameIndex: Send + Sync {
    /// Why a read failed, or why the filters are malformed.
    type Error: Send;

    /// A page of the chats in `chats` whose name meets `matching`, after
    /// `cursor` (`None` on the first page).
    fn chat_names(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        chats: &UnifiedChatSearchArgs,
        matching: NameMatch<'_>,
        limit: u32,
        cursor: Option<SearchMethodCursor>,
    ) -> impl Future<Output = Result<SourcePage, Self::Error>> + Send;

    /// A page of the caller's channels, narrowed by `filters`, whose name as
    /// the caller sees it meets `matching`, after `cursor`;
    /// [`ChannelNamesRead::TimedOut`] when the read runs past its time limit.
    fn channel_names(
        &self,
        user: &MacroUserId<Lowercase<'_>>,
        filters: &ChannelFilters,
        matching: NameMatch<'_>,
        exact_match: bool,
        limit: u32,
        cursor: Option<SearchMethodCursor>,
    ) -> impl Future<Output = Result<ChannelNamesRead, Self::Error>> + Send;
}

/// The CRM companies of the caller's team.
pub trait CrmSearch: Send + Sync {
    /// Proof of the caller's current team membership, read after their turn.
    type Access: Send + Sync;
    /// Why a read failed, or why the filters are malformed.
    type Error: Send;

    /// The caller's current team membership, or `None` without one: no
    /// membership leaves companies out rather than failing the search.
    fn team_access(&self)
    -> impl Future<Output = Result<Option<Self::Access>, Self::Error>> + Send;

    /// A page of the team's companies, narrowed by `filters`, whose name or
    /// domain meets `matching`, after `cursor`.
    fn company_names(
        &self,
        access: &Self::Access,
        filters: &CrmCompanyFilters,
        matching: NameMatch<'_>,
        limit: u32,
        cursor: Option<SearchMethodCursor>,
    ) -> impl Future<Output = Result<SourcePage, Self::Error>> + Send;
}

/// Where a name source resumes, or `None` when it is exhausted.
fn resume_from(cursor: SearchCursorOption) -> Option<Option<SearchMethodCursor>> {
    match cursor {
        SearchCursorOption::Done => None,
        SearchCursorOption::NotDone(cursor) => Some(cursor),
    }
}

/// The chat names page: only for a search that matches names and reaches
/// chats.
pub async fn chat_name_page<Index: NameIndex>(
    index: &Index,
    user: &MacroUserId<Lowercase<'_>>,
    chats: Option<&UnifiedChatSearchArgs>,
    matching: NameMatch<'_>,
    limit: u32,
    cursor: SearchCursorOption,
) -> Result<SourcePage, Index::Error> {
    let (Some(chats), Some(cursor)) = (chats, resume_from(cursor)) else {
        return Ok(SourcePage::done());
    };
    index.chat_names(user, chats, matching, limit, cursor).await
}

/// The channel names page: only for a search that matches names and reaches
/// channels. Channel names depend on the viewer (a DM is named after the
/// other participant), so they are matched where channels are stored rather
/// than in the message index. A read that runs out of time leaves channel
/// names out of the search, done, and says so on the current span.
pub async fn channel_name_page<Index: NameIndex>(
    index: &Index,
    user: &MacroUserId<Lowercase<'_>>,
    channels: Option<&ChannelFilters>,
    matching: NameMatch<'_>,
    exact_match: bool,
    limit: u32,
    cursor: SearchCursorOption,
) -> Result<SourcePage, Index::Error> {
    let (Some(filters), Some(cursor)) = (channels, resume_from(cursor)) else {
        return Ok(SourcePage::done());
    };
    let read = index
        .channel_names(user, filters, matching, exact_match, limit, cursor)
        .await?;
    let (page, outcome) = match read {
        ChannelNamesRead::Page(page) => (page, ChannelNamesOutcome::Read),
        ChannelNamesRead::TimedOut => (SourcePage::done(), ChannelNamesOutcome::TimedOut),
    };
    record_channel_names_outcome(&tracing::Span::current(), outcome);
    Ok(page)
}

/// The CRM companies page: only for a search that matches names and runs
/// under a team receipt. Companies have no content, so a content-only search
/// leaves them out.
pub async fn crm_company_page<Crm: CrmSearch>(
    crm: &Crm,
    access: Option<&Crm::Access>,
    filters: &CrmCompanyFilters,
    matching: NameMatch<'_>,
    limit: u32,
    cursor: SearchCursorOption,
) -> Result<SourcePage, Crm::Error> {
    let (Some(access), Some(cursor)) = (access, resume_from(cursor)) else {
        return Ok(SourcePage::done());
    };
    crm.company_names(access, filters, matching, limit, cursor)
        .await
}
