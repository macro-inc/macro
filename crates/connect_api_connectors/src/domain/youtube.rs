//! The `youtube` connector's read-only tools over YouTube Data and Analytics.

use chrono::NaiveDate;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolError;
use crate::domain::ports::GoogleRest;

pub fn has_tool(name: &str) -> bool {
    matches!(
        name,
        "list_my_channels"
            | "get_channels"
            | "search"
            | "get_videos"
            | "list_playlists"
            | "list_playlist_items"
            | "list_comment_threads"
            | "list_subscriptions"
            | "query_analytics"
            | "list_analytics_groups"
    )
}

fn tool(name: &str, title: &str, description: &str, input: Value) -> Value {
    json!({
        "name": name,
        "title": title,
        "description": description,
        "inputSchema": input,
        "annotations": {
            "title": title,
            "readOnlyHint": true,
            "destructiveHint": false,
            "idempotentHint": true,
            "openWorldHint": true,
        },
    })
}

fn page_schema() -> Value {
    json!({
        "maxResults": {"type": "integer", "minimum": 1, "maximum": 50, "description": "Results per page (default 25)."},
        "pageToken": {"type": "string", "description": "Token for the next page."},
    })
}

fn part_schema(default: &str) -> Value {
    json!({"type": "string", "description": format!("Comma-separated response parts (default {default}).")})
}

pub fn tools() -> Vec<Value> {
    vec![
        tool(
            "list_my_channels",
            "List my channels",
            "List the signed-in user's channels, including each uploads playlist ID in contentDetails.relatedPlaylists.uploads.",
            json!({"type": "object", "properties": {
                "part": part_schema("snippet,statistics,contentDetails"),
                "maxResults": page_schema()["maxResults"], "pageToken": page_schema()["pageToken"],
            }}),
        ),
        tool(
            "get_channels",
            "Get channels",
            "Get channels by comma-separated IDs or an @handle.",
            json!({"type": "object", "properties": {
                "id": {"type": "string", "description": "Comma-separated channel IDs."},
                "forHandle": {"type": "string", "description": "Channel handle, including @."},
                "part": part_schema("snippet,statistics,contentDetails"),
            }}),
        ),
        tool(
            "search",
            "Search YouTube",
            "Search public videos, channels, or playlists, or search the user's videos with forMine.",
            json!({"type": "object", "properties": {
                "q": {"type": "string"}, "type": {"type": "string", "enum": ["video", "channel", "playlist"]},
                "channelId": {"type": "string"}, "order": {"type": "string"},
                "publishedAfter": {"type": "string", "format": "date-time"},
                "publishedBefore": {"type": "string", "format": "date-time"},
                "forMine": {"type": "boolean", "description": "Search the signed-in user's videos; requires type video."},
                "part": part_schema("snippet"),
                "maxResults": page_schema()["maxResults"], "pageToken": page_schema()["pageToken"],
            }}),
        ),
        tool(
            "get_videos",
            "Get videos",
            "Get up to 50 videos by comma-separated IDs.",
            json!({"type": "object", "required": ["id"], "properties": {
                "id": {"type": "string", "description": "Comma-separated video IDs, up to 50."},
                "part": part_schema("snippet,contentDetails,statistics,status"),
            }}),
        ),
        tool(
            "list_playlists",
            "List playlists",
            "List the user's playlists with mine=true or a channel's playlists by channelId.",
            json!({"type": "object", "properties": {
                "mine": {"type": "boolean"}, "channelId": {"type": "string"},
                "part": part_schema("snippet,contentDetails"),
                "maxResults": page_schema()["maxResults"], "pageToken": page_schema()["pageToken"],
            }}),
        ),
        tool(
            "list_playlist_items",
            "List playlist items",
            "List videos in a playlist. A channel's uploads playlist ID is in its contentDetails.relatedPlaylists.uploads.",
            json!({"type": "object", "required": ["playlistId"], "properties": {
                "playlistId": {"type": "string"}, "part": part_schema("snippet,contentDetails"),
                "maxResults": page_schema()["maxResults"], "pageToken": page_schema()["pageToken"],
            }}),
        ),
        tool(
            "list_comment_threads",
            "List comment threads",
            "List comments on a video or all threads related to a channel.",
            json!({"type": "object", "properties": {
                "videoId": {"type": "string"}, "allThreadsRelatedToChannelId": {"type": "string"},
                "order": {"type": "string"}, "searchTerms": {"type": "string"},
                "part": part_schema("snippet,replies"),
                "maxResults": page_schema()["maxResults"], "pageToken": page_schema()["pageToken"],
            }}),
        ),
        tool(
            "list_subscriptions",
            "List subscriptions",
            "List the signed-in user's subscriptions.",
            json!({"type": "object", "properties": {
                "order": {"type": "string"}, "part": part_schema("snippet,contentDetails"),
                "maxResults": page_schema()["maxResults"], "pageToken": page_schema()["pageToken"],
            }}),
        ),
        tool(
            "query_analytics",
            "Query channel analytics",
            "Query the signed-in channel's YouTube Analytics report.",
            json!({"type": "object", "required": ["startDate", "endDate", "metrics"], "properties": {
                "ids": {"type": "string", "description": "Channel selector (default channel==MINE)."},
                "startDate": {"type": "string", "format": "date"}, "endDate": {"type": "string", "format": "date"},
                "metrics": {"type": "string", "description": "Comma-separated metrics, for example views,estimatedMinutesWatched."},
                "dimensions": {"type": "string"}, "filters": {"type": "string"}, "sort": {"type": "string"},
                "maxResults": page_schema()["maxResults"],
                "startIndex": {"type": "integer", "minimum": 1},
            }}),
        ),
        tool(
            "list_analytics_groups",
            "List analytics groups",
            "List the signed-in user's YouTube Analytics groups.",
            json!({"type": "object", "properties": {
                "pageToken": page_schema()["pageToken"],
            }}),
        ),
    ]
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Args {
    part: Option<String>,
    id: Option<String>,
    for_handle: Option<String>,
    q: Option<String>,
    #[serde(rename = "type")]
    kind: Option<String>,
    channel_id: Option<String>,
    order: Option<String>,
    published_after: Option<String>,
    published_before: Option<String>,
    for_mine: Option<bool>,
    mine: Option<bool>,
    playlist_id: Option<String>,
    video_id: Option<String>,
    all_threads_related_to_channel_id: Option<String>,
    search_terms: Option<String>,
    page_token: Option<String>,
    max_results: Option<u32>,
    ids: Option<String>,
    start_date: Option<String>,
    end_date: Option<String>,
    metrics: Option<String>,
    dimensions: Option<String>,
    filters: Option<String>,
    sort: Option<String>,
    start_index: Option<u32>,
}

fn arguments(value: &Value) -> Result<Args, ToolError> {
    let value = if value.is_null() { &json!({}) } else { value };
    serde_json::from_value(value.clone())
        .map_err(|error| ToolError::Failed(format!("Invalid arguments: {error}")))
}

fn required<'a>(name: &str, value: Option<&'a str>) -> Result<&'a str, ToolError> {
    value
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| ToolError::Failed(format!("{name} is required")))
}

fn selector(first: bool, second: bool, names: &str) -> Result<(), ToolError> {
    if first == second {
        Err(ToolError::Failed(format!("Supply exactly one of {names}")))
    } else {
        Ok(())
    }
}

fn max_results(value: Option<u32>) -> Result<String, ToolError> {
    let value = value.unwrap_or(25);
    if !(1..=50).contains(&value) {
        return Err(ToolError::Failed(
            "maxResults must be between 1 and 50".to_owned(),
        ));
    }
    Ok(value.to_string())
}

fn date<'a>(name: &str, value: Option<&'a str>) -> Result<&'a str, ToolError> {
    let value = required(name, value)?;
    NaiveDate::parse_from_str(value, "%Y-%m-%d")
        .map_err(|_| ToolError::Failed(format!("{name} must be YYYY-MM-DD")))?;
    Ok(value)
}

fn add(query: &mut Vec<(&'static str, String)>, key: &'static str, value: Option<&str>) {
    if let Some(value) = value {
        query.push((key, value.to_owned()));
    }
}

fn data_query(args: &Args, default_part: &str) -> Result<Vec<(&'static str, String)>, ToolError> {
    let mut query = by_id_query(args, default_part)?;
    query.push(("maxResults", max_results(args.max_results)?));
    add(&mut query, "pageToken", args.page_token.as_deref());
    Ok(query)
}

/// A lookup by `id` or `forHandle`: YouTube refuses `maxResults` with `id`.
fn by_id_query(args: &Args, default_part: &str) -> Result<Vec<(&'static str, String)>, ToolError> {
    Ok(vec![(
        "part",
        required("part", Some(args.part.as_deref().unwrap_or(default_part)))?.to_owned(),
    )])
}

async fn get(
    api: &dyn GoogleRest,
    token: &str,
    path: &str,
    query: Vec<(&str, String)>,
) -> Result<Value, ToolError> {
    let borrowed: Vec<_> = query
        .iter()
        .map(|(key, value)| (*key, value.as_str()))
        .collect();
    Ok(api.get_json(token, &[path], &borrowed).await?)
}

pub async fn call(
    youtube: &dyn GoogleRest,
    analytics: &dyn GoogleRest,
    token: &str,
    name: &str,
    arguments_value: &Value,
) -> Result<Value, ToolError> {
    if !has_tool(name) {
        return Err(ToolError::Failed("Unknown tool".to_owned()));
    }
    let args = arguments(arguments_value)?;
    match name {
        "list_my_channels" => {
            let mut query = data_query(&args, "snippet,statistics,contentDetails")?;
            query.push(("mine", "true".to_owned()));
            get(youtube, token, "channels", query).await
        }
        "get_channels" => {
            selector(
                args.id.is_some(),
                args.for_handle.is_some(),
                "id or forHandle",
            )?;
            let mut query = by_id_query(&args, "snippet,statistics,contentDetails")?;
            if args.id.is_some() {
                add(&mut query, "id", Some(required("id", args.id.as_deref())?));
            }
            if args.for_handle.is_some() {
                add(
                    &mut query,
                    "forHandle",
                    Some(required("forHandle", args.for_handle.as_deref())?),
                );
            }
            get(youtube, token, "channels", query).await
        }
        "search" => {
            if let Some(kind) = args.kind.as_deref()
                && !matches!(kind, "video" | "channel" | "playlist")
            {
                return Err(ToolError::Failed(
                    "type must be video, channel, or playlist".to_owned(),
                ));
            }
            if args.for_mine == Some(true)
                && args.kind.as_deref().is_some_and(|kind| kind != "video")
            {
                return Err(ToolError::Failed("forMine requires type video".to_owned()));
            }
            let mut query = data_query(&args, "snippet")?;
            add(&mut query, "q", args.q.as_deref());
            add(
                &mut query,
                "type",
                args.kind.as_deref().or(if args.for_mine == Some(true) {
                    Some("video")
                } else {
                    None
                }),
            );
            add(&mut query, "channelId", args.channel_id.as_deref());
            add(&mut query, "order", args.order.as_deref());
            add(
                &mut query,
                "publishedAfter",
                args.published_after.as_deref(),
            );
            add(
                &mut query,
                "publishedBefore",
                args.published_before.as_deref(),
            );
            if let Some(for_mine) = args.for_mine {
                query.push(("forMine", for_mine.to_string()));
            }
            get(youtube, token, "search", query).await
        }
        "get_videos" => {
            let ids = required("id", args.id.as_deref())?;
            if ids.split(',').count() > 50 || ids.split(',').any(|id| id.trim().is_empty()) {
                return Err(ToolError::Failed(
                    "id must contain 1 to 50 video IDs".to_owned(),
                ));
            }
            let mut query = by_id_query(&args, "snippet,contentDetails,statistics,status")?;
            add(&mut query, "id", Some(ids));
            get(youtube, token, "videos", query).await
        }
        "list_playlists" => {
            selector(
                args.mine == Some(true),
                args.channel_id.is_some(),
                "mine=true or channelId",
            )?;
            let mut query = data_query(&args, "snippet,contentDetails")?;
            if args.mine == Some(true) {
                query.push(("mine", "true".to_owned()));
            }
            if args.channel_id.is_some() {
                add(
                    &mut query,
                    "channelId",
                    Some(required("channelId", args.channel_id.as_deref())?),
                );
            }
            get(youtube, token, "playlists", query).await
        }
        "list_playlist_items" => {
            let playlist_id = required("playlistId", args.playlist_id.as_deref())?;
            let mut query = data_query(&args, "snippet,contentDetails")?;
            add(&mut query, "playlistId", Some(playlist_id));
            get(youtube, token, "playlistItems", query).await
        }
        "list_comment_threads" => {
            selector(
                args.video_id.is_some(),
                args.all_threads_related_to_channel_id.is_some(),
                "videoId or allThreadsRelatedToChannelId",
            )?;
            let mut query = data_query(&args, "snippet,replies")?;
            if args.video_id.is_some() {
                add(
                    &mut query,
                    "videoId",
                    Some(required("videoId", args.video_id.as_deref())?),
                );
            }
            if args.all_threads_related_to_channel_id.is_some() {
                add(
                    &mut query,
                    "allThreadsRelatedToChannelId",
                    Some(required(
                        "allThreadsRelatedToChannelId",
                        args.all_threads_related_to_channel_id.as_deref(),
                    )?),
                );
            }
            add(&mut query, "order", args.order.as_deref());
            add(&mut query, "searchTerms", args.search_terms.as_deref());
            get(youtube, token, "commentThreads", query).await
        }
        "list_subscriptions" => {
            let mut query = data_query(&args, "snippet,contentDetails")?;
            query.push(("mine", "true".to_owned()));
            add(&mut query, "order", args.order.as_deref());
            get(youtube, token, "subscriptions", query).await
        }
        "query_analytics" => {
            let start = date("startDate", args.start_date.as_deref())?;
            let end = date("endDate", args.end_date.as_deref())?;
            let metrics = required("metrics", args.metrics.as_deref())?;
            let ids = required("ids", Some(args.ids.as_deref().unwrap_or("channel==MINE")))?;
            let mut query = vec![
                ("ids", ids.to_owned()),
                ("startDate", start.to_owned()),
                ("endDate", end.to_owned()),
                ("metrics", metrics.to_owned()),
            ];
            if args.max_results.is_some() {
                query.push(("maxResults", max_results(args.max_results)?));
            }
            add(&mut query, "dimensions", args.dimensions.as_deref());
            add(&mut query, "filters", args.filters.as_deref());
            add(&mut query, "sort", args.sort.as_deref());
            if let Some(index) = args.start_index {
                if index == 0 {
                    return Err(ToolError::Failed(
                        "startIndex must be at least 1".to_owned(),
                    ));
                }
                query.push(("startIndex", index.to_string()));
            }
            get(analytics, token, "reports", query).await
        }
        "list_analytics_groups" => {
            // groups.list takes no part or maxResults.
            let mut query = vec![("mine", "true".to_owned())];
            add(&mut query, "pageToken", args.page_token.as_deref());
            get(analytics, token, "groups", query).await
        }
        _ => Err(ToolError::Failed("Unknown tool".to_owned())),
    }
}

#[cfg(test)]
mod test;
