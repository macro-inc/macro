use super::*;
use document_storage_rpc::{ErrorCode, ErrorResponse, Search};
use macro_user_id::cowlike::CowLike as _;
use search_types::MatchType;
use search_types::unified::UnifiedSearchResponse;

/// DSS answering every channel name search with one fixed outcome.
struct ChannelNamesAnswer(Option<ErrorCode>);

impl Search for ChannelNamesAnswer {
    type Error = ErrorResponse;

    async fn search_unified(
        &self,
        _: UnifiedSearchQuery,
    ) -> Result<UnifiedSearchResponse, ErrorResponse> {
        unreachable!("only channel names are searched")
    }

    async fn search_channel_names(
        &self,
        _: ChannelNameSearchQuery,
    ) -> Result<ChannelNameSearchResponse, ErrorResponse> {
        match self.0 {
            None => Ok(ChannelNameSearchResponse {
                results: Vec::new(),
                next_cursor: Some("next".into()),
            }),
            Some(code) => Err(ErrorResponse::new(code, "channel name search failed")),
        }
    }
}

fn query() -> ChannelNameSearchQuery {
    ChannelNameSearchQuery {
        acting_user: MacroUserIdStr::parse_from_str("macro|viewer@example.com")
            .unwrap()
            .into_owned(),
        request: ChannelNameSearchRequest {
            query: "ana".into(),
            match_type: MatchType::Partial,
        },
        cursor: None,
        page_size: PAGE_SIZE,
    }
}

#[tokio::test]
async fn a_busy_channel_name_search_leaves_only_channels_out() {
    for channels_only in [false, true] {
        let answered = channel_names(&ChannelNamesAnswer(None), channels_only, query())
            .await
            .expect("an answered search is no error");
        assert_eq!(
            answered
                .and_then(|response| response.next_cursor)
                .as_deref(),
            Some("next")
        );

        let failed = channel_names(
            &ChannelNamesAnswer(Some(ErrorCode::Internal)),
            channels_only,
            query(),
        )
        .await;
        assert!(failed.is_err(), "any other failure still fails the tool");
    }

    let busy = channel_names(
        &ChannelNamesAnswer(Some(ErrorCode::SearchBusy)),
        false,
        query(),
    )
    .await
    .expect("beside other types, a search that ran out of time does not fail the tool");
    assert!(busy.is_none());
}

/// Asked for channels alone, an empty answer would say no channel has the
/// name; a channel name search that ran out of time fails the tool instead.
#[tokio::test]
async fn a_busy_search_for_channels_alone_still_fails() {
    let busy = channel_names(
        &ChannelNamesAnswer(Some(ErrorCode::SearchBusy)),
        true,
        query(),
    )
    .await;
    assert!(busy.is_err());
}
