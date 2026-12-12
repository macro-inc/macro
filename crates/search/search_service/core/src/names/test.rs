use super::*;

/// A store that must not be read.
struct Unread;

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

impl CrmSearch for Unread {
    type Access = ();
    type Error = ();

    async fn team_access(&self) -> Result<Option<()>, ()> {
        unreachable!("team access is not read")
    }

    async fn company_names(
        &self,
        _: &(),
        _: &CrmCompanyFilters,
        _: NameMatch<'_>,
        _: u32,
        _: Option<SearchMethodCursor>,
    ) -> Result<SourcePage, ()> {
        unreachable!("companies are not read")
    }
}

/// A name source left out, or one whose cursor is done, reads nothing and
/// stays done.
#[tokio::test]
async fn a_left_out_or_exhausted_name_source_reads_nothing() {
    let viewer = MacroUserId::parse_from_str("macro|user@example.com")
        .unwrap()
        .lowercase();
    let chats = UnifiedChatSearchArgs::default();
    let channels = ChannelFilters::default();
    let term = || NameMatch {
        term: "plan",
        excluded_terms: &[],
    };

    let left_out = chat_name_page(
        &Unread,
        &viewer,
        None,
        term(),
        10,
        SearchCursorOption::default(),
    )
    .await
    .unwrap();
    assert!(left_out.hits.is_empty() && left_out.next.is_done());

    let exhausted = chat_name_page(
        &Unread,
        &viewer,
        Some(&chats),
        term(),
        10,
        SearchCursorOption::Done,
    )
    .await
    .unwrap();
    assert!(exhausted.next.is_done());

    let exhausted = channel_name_page(
        &Unread,
        &viewer,
        Some(&channels),
        term(),
        false,
        10,
        SearchCursorOption::Done,
    )
    .await
    .unwrap();
    assert!(exhausted.next.is_done());

    let no_receipt = crm_company_page(
        &Unread,
        None,
        &CrmCompanyFilters::default(),
        term(),
        10,
        SearchCursorOption::default(),
    )
    .await
    .unwrap();
    assert!(no_receipt.next.is_done());
}
