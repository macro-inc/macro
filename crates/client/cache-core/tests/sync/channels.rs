//! A sync page dates channel entries like any other response.

use super::*;
use cache_core::channel_timeline::{TIMELINE_HEAD, TIMELINE_START};

#[path = "../support/channels.rs"]
#[expect(dead_code, reason = "the sync tests use only part of the channel support")]
mod channels;

const FIELDS: &str = "__typename id channelId sortKey threadId deletedAt content";

fn message_lane_query() -> String {
    format!(
        "query SoupBackfillSyncChannelMessage($input: SoupInput!, $c: ID!, $m: ID!) {{ user {{ id \
         soup(input: $input) {{ items {{ __typename id }} nextCursor }} \
         channelMessage(channelId: $c, messageId: $m) {{ __typename seq message {{ {FIELDS} }} }} }} }}"
    )
}

/// A lane page that carries message `m1` as read at `seq`.
fn message_page(seq: &str, content: &str) -> Json {
    let message = channels::saying(channels::message("c1", "m1", "10", None), content);
    json!({
        "type": "page",
        "lane": "messages",
        "page": 0,
        "variables": {"input": {"initial": {"limit": 2}}, "c": "c1", "m": "m1"},
        "response": {"data": {"user": {"id": "viewer",
            "soup": {"items": [], "nextCursor": null},
            "channelMessage": {"__typename": "GraphqlChannelMessageRead", "seq": seq, "message": message},
        }}},
        "items": 0,
        "resume": null,
    })
}

#[test]
fn a_sync_page_never_replaces_newer_channel_content() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let whole = channels::page(
            "c1",
            "12",
            vec![channels::coverage(None, TIMELINE_START, TIMELINE_HEAD)],
        );
        let held = channels::saying(channels::message("c1", "m1", "10", None), "edited");
        channels::write_page(&mut engine, "c1", "12", &[held], Some(&whole))
            .await
            .unwrap();

        let query = message_lane_query();
        let plan = args(vec![lane(
            "messages",
            &query,
            "soup",
            json!({"kind": "hydrate", "members": false}),
        )]);
        let mut run = start(&mut engine, &plan).await;
        // A page read before the edit arrives after it.
        run_stream(
            &mut engine,
            &mut run,
            &ndjson(&[message_page("11", "original")]),
        )
        .await
        .unwrap();
        assert_eq!(
            channels::content(&mut engine, "m1").await.as_deref(),
            Some("edited")
        );

        // One read after it replaces it.
        run_stream(
            &mut engine,
            &mut run,
            &ndjson(&[message_page("13", "edited again")]),
        )
        .await
        .unwrap();
        assert_eq!(
            channels::content(&mut engine, "m1").await.as_deref(),
            Some("edited again")
        );
    });
}

#[test]
fn a_sync_page_keeps_no_channel_read_on_the_viewer() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let query = message_lane_query();
        let plan = args(vec![lane(
            "messages",
            &query,
            "soup",
            json!({"kind": "hydrate", "members": false}),
        )]);
        let mut run = start(&mut engine, &plan).await;
        // A read that found no message holds no channel entry, so it takes
        // the fast path; the timeline answers channel reads, never the viewer.
        let mut page = message_page("11", "unused");
        page["response"]["data"]["user"]["channelMessage"]["message"] = Json::Null;
        run_stream(&mut engine, &mut run, &ndjson(&[page]))
            .await
            .unwrap();
        let viewer = EntityKey::entity("GraphqlUser", &["viewer"]);
        let stored = engine.storage().get_batch(&[viewer]).await.unwrap();
        let fields = stored[0].as_ref().map(|record| {
            record
                .fields
                .keys()
                .filter(|field| field.starts_with("channel"))
                .cloned()
                .collect::<Vec<_>>()
        });
        assert_eq!(fields, Some(Vec::new()));
    });
}
