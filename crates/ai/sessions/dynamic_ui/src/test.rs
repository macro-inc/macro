use crate::{View, Widget, decode_view, present_view_schema};
use serde_json::json;

/// One of every widget, with every field the types name.
#[test]
fn a_view_of_every_widget_decodes() {
    let view = json!({
        "title": "Everything",
        "widgets": [
            { "type": "md", "markdown": "**Shipped** the agenda." },
            {
                "type": "timeline",
                "title": "Today",
                "events": [{
                    "time": "9:00am",
                    "title": "Standup",
                    "description": "Daily",
                    "entity": { "id": "doc-1", "type": "document" },
                    "future": true
                }]
            },
            {
                "type": "list",
                "title": "Initiatives",
                "source": { "kind": "items", "entities": [{ "id": "init-1", "type": "initiative" }] },
                "groupBy": "project",
                "limit": 5
            },
            {
                "type": "list",
                "source": {
                    "kind": "query",
                    "query": {
                        "include": { "documentId": ["doc-1"], "channelId": ["channel-1"] },
                        "documentWhere": [{ "op": "not", "clause": { "include": { "documentDone": true } } }],
                        "emailView": "inbox"
                    }
                }
            },
            { "type": "channelMessage", "channelId": "channel-1", "messageId": "message-1" },
            { "type": "events", "title": "This week", "events": [{ "eventId": "event-1", "occurrenceKey": "2026-10-14" }] },
            { "type": "cards", "title": "Docs", "items": [{ "type": "document", "id": "doc-1" }, { "type": "database", "id": "database-1" }] },
            {
                "type": "tags",
                "title": "Engineering tags",
                "tags": [{
                    "label": "Type",
                    "description": "What kind of work it is",
                    "children": [{ "label": "bug", "color": "red", "tagId": "tag-1" }]
                }]
            },
            {
                "type": "agentUpdates",
                "items": [{
                    "session": { "id": "session-1" },
                    "sessionName": "Signing",
                    "harness": "opencode",
                    "kind": "tool_approval",
                    "since": "2026-10-30T20:00:00Z"
                }]
            },
            {
                "type": "botCredential",
                "botId": "bot-1",
                "label": "github-webhook",
                "expiresAt": "2027-01-01T00:00:00Z"
            },
            {
                "type": "chart",
                "kind": "bar",
                "title": "Trial starts per day",
                "labels": ["2026-11-20", "2026-11-21"],
                "series": [
                    { "name": "Trials", "values": [4.0, 7.5] },
                    { "name": "Paid", "values": [1.0, 0.0] }
                ]
            },
            {
                "type": "container",
                "direction": "row",
                "gap": 8,
                "wrap": false,
                "align": "start",
                "justify": "between",
                "title": "Side by side",
                "children": [
                    { "type": "md", "markdown": "Left" },
                    { "type": "container", "children": [{ "type": "md", "markdown": "Nested" }] }
                ]
            }
        ]
    });
    let decoded = decode_view(&view).expect("every widget decodes");
    assert_eq!(serde_json::to_value(&decoded).unwrap(), view);
}

/// The model's schema negates only a clause, but a view that negates a
/// combination, as the web's query can, still decodes.
#[test]
fn a_negated_combination_decodes() {
    let view = json!({
        "widgets": [{
            "type": "list",
            "source": {
                "kind": "query",
                "query": {
                    "documentWhere": {
                        "op": "not",
                        "clause": {
                            "op": "or",
                            "clauses": [
                                { "include": { "documentDone": true } },
                                { "op": "not", "clause": { "op": "and", "clauses": [] } }
                            ]
                        }
                    }
                }
            }
        }]
    });
    let decoded = decode_view(&view).expect("a negated combination decodes");
    assert_eq!(serde_json::to_value(&decoded).unwrap(), view);
}

/// The model passes macro.agentSessions.updates() items unchanged.
#[test]
fn agent_updates_take_the_sdk_items_as_they_serialize() {
    let view = json!({
        "widgets": [{
            "type": "agentUpdates",
            "items": [{
                "session": { "id": "session-1", "url": "https://macro.com/app/agent/session-1" },
                "sessionName": "Signing",
                "harness": "opencode",
                "pullRequestUrl": "https://github.com/o/r/pull/1",
                "kind": "permission",
                "summary": "Signing wants to run codesign",
                "since": "2026-10-30T20:00:00Z",
                "options": ["Allow"]
            }]
        }]
    });
    assert_eq!(
        serde_json::to_value(decode_view(&view).unwrap()).unwrap(),
        json!({
            "widgets": [{
                "type": "agentUpdates",
                "items": [{
                    "session": { "id": "session-1" },
                    "sessionName": "Signing",
                    "harness": "opencode",
                    "kind": "permission",
                    "since": "2026-10-30T20:00:00Z"
                }]
            }]
        })
    );
}

#[test]
fn fields_the_types_do_not_name_are_dropped() {
    let view = json!({
        "title": "Notes",
        "theme": "dark",
        "widgets": [{ "type": "md", "markdown": "Hi", "style": { "bold": true } }]
    });
    assert_eq!(
        decode_view(&view),
        Ok(View {
            title: Some("Notes".to_owned()),
            widgets: vec![Widget::Md {
                markdown: "Hi".to_owned()
            }],
        })
    );
}

/// A channel message or thread a view names carries its channel, so the web
/// can load and open it.
#[test]
fn a_channel_message_with_its_channel_decodes() {
    let view = json!({ "widgets": [{ "type": "timeline", "events": [{
        "time": "Tuesday",
        "title": "Sick",
        "entity": { "id": "message-1", "type": "channel_message", "channelId": "channel-1" }
    }] }] });
    let decoded = decode_view(&view).expect("decodes");
    let Widget::Timeline { events, .. } = &decoded.widgets[0] else {
        panic!("a timeline");
    };
    let entity = events[0].entity.as_ref().expect("an entity");
    assert_eq!(entity.channel_id.as_deref(), Some("channel-1"));
    assert_eq!(
        serde_json::to_value(entity).expect("serializes"),
        json!({ "id": "message-1", "type": "channel_message", "channelId": "channel-1" })
    );
}

/// The views the old schema check turned back, each still turned back, with
/// where the problem is.
#[test]
fn what_the_renderer_cannot_draw_is_named_by_its_place() {
    let widget_types = "`md`, `timeline`, `list`, `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart`, `container`";
    let cases = [
        (
            json!({ "widgets": [{ "type": "markdown", "markdown": "### Routines" }] }),
            format!("view.widgets[0].type should be one of {widget_types}"),
        ),
        (
            json!({ "widgets": [{ "type": "list", "title": "Created docs" }] }),
            r#"view.widgets[0] is missing "source""#.to_owned(),
        ),
        (
            json!({ "widgets": [{ "type": "container", "children": [{ "type": "channelMessage", "channelId": "channel-1" }] }] }),
            r#"view.widgets[0] is missing "messageId""#.to_owned(),
        ),
        (
            json!({ "widgets": [{ "type": "list", "source": { "entities": [] } }] }),
            r#"view.widgets[0] is missing "kind""#.to_owned(),
        ),
        (
            json!({ "widgets": [{ "title": "No type" }] }),
            r#"view.widgets[0] is missing "type""#.to_owned(),
        ),
        (
            json!({ "widgets": {} }),
            "view.widgets should be an array, not an object".to_owned(),
        ),
        (
            json!({ "widgets": [{ "type": "container", "gap": 9, "children": [] }] }),
            "view.widgets[0] should be less or equal to 8".to_owned(),
        ),
        (
            json!({ "widgets": [{ "type": "tags", "title": "Created tags" }] }),
            r#"view.widgets[0] is missing "tags""#.to_owned(),
        ),
        (
            json!({ "widgets": [{ "type": "cards", "items": [{ "type": "spaceship", "id": "s-1" }] }] }),
            "view.widgets[0] should be one of `document`, `database`, `email_thread`, `calendar_event`, `project`, `channel`, `routine`, `form`, `initiative`"
                .to_owned(),
        ),
        (
            json!({ "widgets": [{ "type": "tags", "tags": [{ "label": "Type", "children": [{ "color": "red" }] }] }] }),
            r#"view.widgets[0] is missing "label""#.to_owned(),
        ),
        (
            json!({ "widgets": [{ "type": "timeline", "events": [
                { "time": "Monday", "title": "Kickoff", "entity": { "id": "doc-1", "type": "document" } },
                { "time": "Tuesday", "title": "Sick", "entity": { "id": "message-1", "type": "channel_message" } }
            ] }] }),
            r#"view.widgets[0].events[1].entity is missing "channelId": the channel the message is in"#.to_owned(),
        ),
        (
            json!({ "widgets": [{ "type": "container", "children": [{ "type": "timeline", "events": [
                { "time": "Monday", "title": "Thread", "entity": { "id": "thread-1", "type": "channel_thread", "channelId": " " } }
            ] }] }] }),
            r#"view.widgets[0].children[0].events[0].entity is missing "channelId": the channel the message is in"#.to_owned(),
        ),
        (
            json!({ "widgets": [{ "type": "list", "source": { "kind": "items", "entities": [
                { "id": "message-1", "type": "channel_message", "channelId": "channel-1" },
                { "id": "message-2", "type": "channel_message" }
            ] } }] }),
            r#"view.widgets[0].source.entities[1] is missing "channelId": the channel the message is in"#.to_owned(),
        ),
        (json!({}), r#"view is missing "widgets""#.to_owned()),
    ];
    for (view, problem) in cases {
        assert_eq!(decode_view(&view), Err(problem), "{view}");
    }
}

fn chart(labels: serde_json::Value, series: serde_json::Value) -> serde_json::Value {
    json!({
        "widgets": [
            { "type": "md", "markdown": "Lead-in" },
            { "type": "chart", "kind": "line", "title": "Signups", "labels": labels, "series": series }
        ]
    })
}

/// A chart the renderer cannot draw says what to change, by count, so the
/// model can present it again.
#[test]
fn a_chart_that_cannot_be_drawn_says_what_to_change() {
    let many: Vec<String> = (0..301).map(|day| format!("day {day}")).collect();
    let one = |values: serde_json::Value| json!([{ "name": "Signups", "values": values }]);
    let cases = [
        (
            chart(json!(many), one(json!(vec![1.0; 301]))),
            "view.widgets[1] should have at most 300 labels; group the points into fewer, wider buckets",
        ),
        (
            chart(json!([]), one(json!([]))),
            "view.widgets[1] should have at least one label",
        ),
        (
            chart(json!(["Mon", "Mon"]), one(json!([1, 2]))),
            "view.widgets[1] should have distinct labels",
        ),
        (
            chart(json!(["Mon"]), json!([])),
            "view.widgets[1] should have one to 5 series",
        ),
        (
            chart(
                json!(["Mon"]),
                json!(
                    (0..6)
                        .map(|n| json!({ "name": format!("s{n}"), "values": [1] }))
                        .collect::<Vec<_>>()
                ),
            ),
            "view.widgets[1] should have one to 5 series",
        ),
        (
            chart(
                json!(["Mon"]),
                json!([{ "name": "Trials", "values": [1] }, { "name": " Trials ", "values": [2] }]),
            ),
            "view.widgets[1] should give every series its own name",
        ),
        (
            chart(json!(["Mon"]), json!([{ "name": " ", "values": [1] }])),
            "view.widgets[1] should give every series its own name",
        ),
        (
            chart(
                json!(["Mon", "Tue"]),
                json!([{ "name": "Trials", "values": [1, 2] }, { "name": "Paid", "values": [1] }]),
            ),
            "view.widgets[1] should give series[1] 2 values, one per label",
        ),
        (
            chart(json!(["Mon"]), one(json!([null]))),
            "view.widgets[1] should be a number, not null",
        ),
        (
            chart(json!(["Mon"]), one(json!(["3"]))),
            "view.widgets[1] should be a number, not a string",
        ),
        (
            json!({ "widgets": [{ "type": "chart", "kind": "pie", "title": "Share", "labels": ["A"], "series": [] }] }),
            "view.widgets[0] should be `bar` or `line`",
        ),
        (
            json!({ "widgets": [{ "type": "chart", "kind": "bar", "title": "Share", "labels": ["A"] }] }),
            r#"view.widgets[0] is missing "series""#,
        ),
    ];
    for (view, problem) in cases {
        assert_eq!(decode_view(&view), Err(problem.to_owned()), "{view}");
    }
}

#[test]
fn a_problem_never_repeats_what_the_view_holds() {
    let cases = [
        json!({ "title": 7, "widgets": [] }),
        json!({ "widgets": ["private text"] }),
        json!({ "widgets": [{ "type": "private type" }] }),
        json!({ "widgets": [{ "type": "md", "markdown": 4242 }] }),
        json!({ "widgets": [{ "type": "container", "gap": "private gap", "children": [] }] }),
        json!({ "widgets": [{ "type": "list", "source": { "kind": "items", "entities": [{ "id": "a", "type": "private kind" }] } }] }),
        chart(
            json!(["private day", "private day"]),
            json!([{ "name": "private", "values": [1, 2] }]),
        ),
        chart(
            json!(["private day"]),
            json!([{ "name": "private", "values": ["4242"] }]),
        ),
        chart(
            json!(["private day"]),
            json!([{ "name": "private", "values": [4242, 4242] }]),
        ),
        json!({ "widgets": [{ "type": "chart", "kind": "private kind", "title": "private", "labels": [], "series": [] }] }),
        json!({ "widgets": [{ "type": "timeline", "events": [{ "time": "private", "title": "private", "entity": { "id": "4242", "type": "channel_message" } }] }] }),
        json!("private view"),
    ];
    for view in cases {
        let problem = decode_view(&view).expect_err("turned back");
        assert!(
            !problem.contains("private") && !problem.contains("4242"),
            "{problem}"
        );
    }
}

/// Maps are sorted: serde_json keeps insertion order only when a build
/// unifies its `preserve_order` feature.
#[test]
fn the_present_view_schema_is_pinned() {
    let schema: serde_json::Value =
        serde_json::from_str(&present_view_schema()).expect("the schema is JSON");
    insta::with_settings!({ sort_maps => true }, {
        insta::assert_json_snapshot!(schema);
    });
}
