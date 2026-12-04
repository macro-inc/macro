use super::*;
use crate::api::search::simple::test_support::UnreachableChannelNames;
use channels_core::channel_names::{
    ChannelNameMatch, ChannelNamePattern, ChannelNameSearch, ChannelNames, ChannelNamesFuture,
};
use search_cursor_types::SearchCursorOption;

/// Organization channels no longer exist, so an `org_id` filter matches no
/// channel. The search returns without consulting the channel names port.
#[tokio::test]
async fn org_filter_matches_no_channel_names() {
    let user_id = MacroUserId::parse_from_str("macro|member@example.com")
        .unwrap()
        .lowercase();
    let filters = ChannelFilters {
        org_id: Some(42),
        ..Default::default()
    };

    let (hits, cursor) = search_names(
        &UnreachableChannelNames(None),
        &user_id,
        &filters,
        "macro".to_string(),
        &[],
        false,
        10,
        SearchCursorOption::NotDone(None),
    )
    .await
    .expect("an org filter is not an error");

    assert!(hits.is_empty());
    assert!(cursor.is_done());
}

/// The channel name search span says how long the term is and how many words
/// it leaves out, never what they are or who searched.
#[tokio::test]
async fn the_name_search_span_leaves_out_the_words_and_the_searcher() {
    let (fields, _guard) = crate::api::search::span_capture::SpanFields::install();
    let user_id = MacroUserId::parse_from_str("macro|member@example.com")
        .unwrap()
        .lowercase();

    search_names(
        &UnreachableChannelNames(None),
        &user_id,
        &ChannelFilters::default(),
        "severance offer".to_string(),
        &["redundancy plan".to_string()],
        false,
        10,
        SearchCursorOption::Done,
    )
    .await
    .expect("an exhausted cursor returns before looking up channel names");

    let span = fields.of("search_names");
    assert_eq!(span["term_len"], "15");
    assert_eq!(span["excluded_terms"], "1");
    assert!(!span.contains_key("user_id"));
    assert!(span.values().all(|value| {
        !value.contains("severance") && !value.contains("redundancy") && !value.contains('@')
    }));
}

/// Records the name searches it is asked for and matches nothing.
#[derive(Default)]
struct RecordingChannelNames(std::sync::Mutex<Vec<Vec<ChannelNamePattern>>>);

impl ChannelNames for RecordingChannelNames {
    type Err = sqlx::Error;

    fn batch_resolve_channel_names<'a>(
        &'a self,
        _: &'a [sqlx::types::Uuid],
        _: macro_user_id::user_id::MacroUserIdStr<'a>,
    ) -> ChannelNamesFuture<'a, std::collections::HashMap<sqlx::types::Uuid, String>, Self::Err>
    {
        Box::pin(async { Ok(std::collections::HashMap::new()) })
    }

    fn resolve_channel_name_for_viewers<'a>(
        &'a self,
        _: sqlx::types::Uuid,
        _: &'a [macro_user_id::user_id::MacroUserIdStr<'a>],
    ) -> ChannelNamesFuture<
        'a,
        std::collections::HashMap<macro_user_id::user_id::MacroUserIdStr<'static>, String>,
        Self::Err,
    > {
        Box::pin(async { Ok(std::collections::HashMap::new()) })
    }

    fn match_channel_names<'a>(
        &'a self,
        search: ChannelNameSearch<'a>,
    ) -> ChannelNamesFuture<'a, Vec<ChannelNameMatch>, Self::Err> {
        self.0.lock().unwrap().push(search.patterns.to_vec());
        Box::pin(async { Ok(Vec::new()) })
    }
}

/// The Search field sends a quoted query as typed, quotes and all, with exact
/// matching: the quotes are left out, so the whole address is what the channel
/// names port matches members by. Which channels that address then finds is
/// `channels_outbound::channel_name`'s to test.
#[tokio::test]
async fn a_quoted_address_is_searched_without_its_quotes() {
    let viewer = MacroUserId::parse_from_str("macro|viewer@example.com")
        .unwrap()
        .lowercase();
    let names = RecordingChannelNames::default();

    search_names(
        &names,
        &viewer,
        &ChannelFilters::default(),
        r#""ana@example.com""#.to_string(),
        &[],
        true,
        20,
        SearchCursorOption::NotDone(None),
    )
    .await
    .unwrap();

    let searches = names.0.lock().unwrap();
    let [patterns] = searches.as_slice() else {
        panic!("one name search, got {searches:?}");
    };
    let [pattern] = patterns.as_slice() else {
        panic!("one pattern for the one quoted term, got {patterns:?}");
    };
    let address = pattern
        .member_address
        .as_deref()
        .expect("an address term matches members");
    assert!(address.contains("ana@example.com"), "{address}");
    assert!(
        !address.contains('"') && !pattern.name.contains('"'),
        "{pattern:?}"
    );
}
