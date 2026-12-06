use std::collections::HashSet;

use serde_json::{Value, json};
use url::Url;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path, query_param, query_param_is_missing},
};

use super::{call, has_tool, tools};
use crate::{inbound::mcp_server::ToolError, outbound::google_rest::GoogleApis};

async fn run(server: &MockServer, name: &str, args: Value) -> Result<Value, ToolError> {
    let apis = GoogleApis::with_base_url(Url::parse(&server.uri()).unwrap()).unwrap();
    call(&apis.youtube, &apis.youtube_analytics, "token", name, &args).await
}

async fn check(name: &str, args: Value, endpoint: &str, params: &[(&str, &str)]) {
    let server = MockServer::start().await;
    let mut mock = Mock::given(method("GET")).and(path(endpoint));
    for (key, value) in params {
        mock = mock.and(query_param(*key, *value));
    }
    let response = json!({"items": [{"id": name}], "nextPageToken": "next", "extra": 1});
    mock.respond_with(ResponseTemplate::new(200).set_body_json(response.clone()))
        .expect(1)
        .mount(&server)
        .await;
    assert_eq!(
        run(&server, name, args)
            .await
            .unwrap_or_else(|_| panic!("{name} failed")),
        response
    );
    server.verify().await;
}

#[test]
fn tool_names_are_unique_and_read_only() {
    let definitions = tools();
    let names: HashSet<_> = definitions
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect();
    assert_eq!(definitions.len(), 10);
    assert_eq!(names.len(), definitions.len());
    for tool in &definitions {
        assert!(has_tool(tool["name"].as_str().unwrap()));
        assert_eq!(tool["annotations"]["readOnlyHint"], true);
        assert_eq!(tool["annotations"]["destructiveHint"], false);
    }
    assert!(!has_tool("delete_video"));
}

#[tokio::test]
async fn channels_and_videos_use_data_api() {
    check(
        "list_my_channels",
        json!({"pageToken": "p", "maxResults": 10}),
        "/youtube/v3/channels",
        &[
            ("mine", "true"),
            ("part", "snippet,statistics,contentDetails"),
            ("maxResults", "10"),
            ("pageToken", "p"),
        ],
    )
    .await;
    check(
        "get_channels",
        json!({"id": "a,b", "part": "snippet"}),
        "/youtube/v3/channels",
        &[("id", "a,b"), ("part", "snippet")],
    )
    .await;
    check(
        "get_channels",
        json!({"forHandle": "@a b"}),
        "/youtube/v3/channels",
        &[("forHandle", "@a b")],
    )
    .await;
    check(
        "get_videos",
        json!({"id": "v1,v2"}),
        "/youtube/v3/videos",
        &[
            ("id", "v1,v2"),
            ("part", "snippet,contentDetails,statistics,status"),
        ],
    )
    .await;
}

#[tokio::test]
async fn search_and_collections_pass_filters_and_pagination() {
    check("search", json!({"q": "cats & dogs", "type": "video", "channelId": "c", "order": "date", "publishedAfter": "2026-01-01T00:00:00Z", "publishedBefore": "2026-02-01T00:00:00Z", "forMine": true, "pageToken": "p"}),
        "/youtube/v3/search", &[("q", "cats & dogs"), ("type", "video"), ("channelId", "c"), ("order", "date"), ("publishedAfter", "2026-01-01T00:00:00Z"), ("publishedBefore", "2026-02-01T00:00:00Z"), ("forMine", "true"), ("pageToken", "p")]).await;
    check(
        "list_playlists",
        json!({"mine": true}),
        "/youtube/v3/playlists",
        &[("mine", "true")],
    )
    .await;
    check(
        "list_playlists",
        json!({"channelId": "c"}),
        "/youtube/v3/playlists",
        &[("channelId", "c")],
    )
    .await;
    check(
        "list_playlist_items",
        json!({"playlistId": "uploads", "maxResults": 50}),
        "/youtube/v3/playlistItems",
        &[("playlistId", "uploads"), ("maxResults", "50")],
    )
    .await;
    check(
        "list_comment_threads",
        json!({"videoId": "v", "order": "time", "searchTerms": "good"}),
        "/youtube/v3/commentThreads",
        &[("videoId", "v"), ("order", "time"), ("searchTerms", "good")],
    )
    .await;
    check(
        "list_comment_threads",
        json!({"allThreadsRelatedToChannelId": "c"}),
        "/youtube/v3/commentThreads",
        &[("allThreadsRelatedToChannelId", "c")],
    )
    .await;
    check(
        "list_subscriptions",
        json!({"order": "alphabetical"}),
        "/youtube/v3/subscriptions",
        &[("mine", "true"), ("order", "alphabetical")],
    )
    .await;
}

#[tokio::test]
async fn analytics_uses_analytics_api_and_encodes_filters() {
    check("query_analytics", json!({"startDate": "2026-01-01", "endDate": "2026-01-31", "metrics": "views,estimatedMinutesWatched", "dimensions": "day", "filters": "video==a,b", "sort": "-views", "startIndex": 2}),
        "/v2/reports", &[("ids", "channel==MINE"), ("startDate", "2026-01-01"), ("endDate", "2026-01-31"), ("metrics", "views,estimatedMinutesWatched"), ("dimensions", "day"), ("filters", "video==a,b"), ("sort", "-views"), ("startIndex", "2")]).await;
    check(
        "list_analytics_groups",
        json!({"pageToken": "p"}),
        "/v2/groups",
        &[("mine", "true"), ("pageToken", "p")],
    )
    .await;
}

#[tokio::test]
async fn invalid_arguments_fail_before_http() {
    let apis = GoogleApis::with_base_url(Url::parse("http://127.0.0.1:1").unwrap()).unwrap();
    for (name, args, expected) in [
        ("get_channels", json!({}), "id or forHandle"),
        ("get_channels", json!({"forHandle": " "}), "forHandle"),
        ("get_videos", json!({}), "id"),
        ("get_videos", json!({"id": "v,"}), "id"),
        ("list_playlists", json!({}), "mine=true or channelId"),
        (
            "list_playlist_items",
            json!({"playlistId": " "}),
            "playlistId",
        ),
        (
            "list_comment_threads",
            json!({}),
            "videoId or allThreadsRelatedToChannelId",
        ),
        (
            "search",
            json!({"forMine": true, "type": "channel"}),
            "type video",
        ),
        (
            "list_subscriptions",
            json!({"maxResults": 51}),
            "maxResults",
        ),
        (
            "query_analytics",
            json!({"endDate": "2026-01-31", "metrics": "views"}),
            "startDate",
        ),
        (
            "query_analytics",
            json!({"startDate": "yesterday", "endDate": "2026-01-31", "metrics": "views"}),
            "YYYY-MM-DD",
        ),
        (
            "query_analytics",
            json!({"startDate": "2026-01-01", "endDate": "2026-01-31"}),
            "metrics",
        ),
    ] {
        match call(&apis.youtube, &apis.youtube_analytics, "token", name, &args).await {
            Err(ToolError::Failed(message)) => {
                assert!(message.contains(expected), "{name}: {message}")
            }
            _ => panic!("expected invalid argument for {name}"),
        }
    }
}

#[tokio::test]
async fn lookups_by_id_and_groups_send_no_max_results() {
    for (name, args, endpoint) in [
        ("get_videos", json!({"id": "v1"}), "/youtube/v3/videos"),
        ("get_channels", json!({"id": "c1"}), "/youtube/v3/channels"),
        ("list_analytics_groups", json!({}), "/v2/groups"),
        (
            "query_analytics",
            json!({"startDate": "2026-01-01", "endDate": "2026-01-31", "metrics": "views"}),
            "/v2/reports",
        ),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path(endpoint))
            .and(query_param_is_missing("maxResults"))
            .respond_with(ResponseTemplate::new(200).set_body_json(json!({})))
            .expect(1)
            .mount(&server)
            .await;
        run(&server, name, args)
            .await
            .unwrap_or_else(|_| panic!("{name} sent maxResults"));
        server.verify().await;
    }
}

#[tokio::test]
async fn unauthorized_refreshes() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/youtube/v3/channels"))
        .respond_with(ResponseTemplate::new(401))
        .expect(1)
        .mount(&server)
        .await;
    assert!(matches!(
        run(&server, "list_my_channels", json!({})).await,
        Err(ToolError::Unauthorized)
    ));
    server.verify().await;
}
