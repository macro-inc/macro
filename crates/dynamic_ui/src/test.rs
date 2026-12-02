use crate::{Offer, View, Widget, decode_view, present_view_schema};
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
                "type": "chart",
                "kind": "area",
                "title": "Revenue",
                "labels": ["2026-11-20", "2026-11-21"],
                "series": [
                    { "name": "New", "values": [4.0, 7.5] },
                    { "name": "Renewals", "values": [1.0, 0.0] }
                ],
                "subtitle": "Per day",
                "stacked": true,
                "horizontal": false,
                "format": { "style": "currency", "currency": "EUR", "decimals": 0 },
                "goal": 10.0,
                "summary": "Revenue per day"
            },
            {
                "type": "table",
                "title": "Invoices",
                "columns": [
                    { "label": "Customer" },
                    { "label": "Amount", "align": "end", "format": { "style": "number", "unit": "hrs", "decimals": 2 } }
                ],
                "rows": [["Acme", 12.5], ["Globex", null]],
                "caption": "Unpaid only",
                "summary": "Two unpaid invoices"
            },
            {
                "type": "stats",
                "title": "This week",
                "items": [
                    {
                        "label": "Signups",
                        "value": 42.0,
                        "format": { "style": "number" },
                        "delta": { "value": 0.12, "format": { "style": "percent" }, "better": "up" },
                        "caption": "vs. last week",
                        "trend": [1.0, 2.0, 3.0],
                        "progress": 0.5
                    },
                    { "label": "Quarter", "value": "Q3" }
                ],
                "summary": "Signups rose"
            },
            {
                "type": "comparison",
                "title": "Plans",
                "options": [
                    {
                        "name": "Annual",
                        "summary": "Billed yearly",
                        "badge": "Cheapest",
                        "recommended": true,
                        "facts": [{ "label": "Price", "value": "$100" }],
                        "pros": ["Cheaper"],
                        "cons": ["Upfront"]
                    },
                    { "name": "Monthly" }
                ],
                "summary": "Annual against monthly"
            },
            {
                "type": "choices",
                "prompt": "Which plan?",
                "options": [
                    { "label": "Annual", "description": "Billed yearly", "reply": "Go annual" },
                    { "label": "Monthly", "reply": "Go monthly" }
                ],
                "allowOther": true,
                "multiple": false,
                "summary": "Pick a plan"
            },
            { "type": "callout", "tone": "warning", "title": "Heads up", "markdown": "Renewal is **Friday**.", "summary": "Renewal due" },
            {
                "type": "steps",
                "title": "Rollout",
                "items": [
                    { "title": "Ship", "description": "To dev", "status": "done", "owner": "Sam", "due": "2026-12-15" },
                    { "title": "Announce", "status": "todo" }
                ],
                "summary": "Rollout plan"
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
    let decoded =
        crate::decode_offered_view(&view, Offer::GenerativeUi).expect("every widget decodes");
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

/// The views the old schema check turned back, each still turned back, with
/// where the problem is.
#[test]
fn what_the_renderer_cannot_draw_is_named_by_its_place() {
    // Generative UI's widgets are left out: a model not offered them reads
    // this too.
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
        widget(
            json!({ "type": "table", "columns": [{ "label": "private" }], "rows": [[{ "private": 4242 }]] }),
        ),
        widget(json!({ "type": "stats", "items": [{ "label": "private", "value": [4242] }] })),
        widget(json!({ "type": "callout", "tone": "private tone", "markdown": "private" })),
        widget(
            json!({ "type": "chart", "kind": "bar", "title": "T", "labels": ["A"], "series": [{ "name": "s", "values": [1] }], "format": { "style": "currency", "currency": "private" } }),
        ),
        json!("private view"),
    ];
    for view in cases {
        let problem =
            crate::decode_offered_view(&view, Offer::GenerativeUi).expect_err("turned back");
        assert!(
            !problem.contains("private") && !problem.contains("4242"),
            "{problem}"
        );
        if let Err(problem) = decode_view(&view) {
            assert!(
                !problem.contains("private") && !problem.contains("4242"),
                "{problem}"
            );
        }
    }
}

/// Maps are sorted: serde_json keeps insertion order only when a build
/// unifies its `preserve_order` feature.
#[test]
fn the_present_view_schema_is_pinned() {
    let schema: serde_json::Value =
        serde_json::from_str(&present_view_schema(Offer::Views)).expect("the schema is JSON");
    insta::with_settings!({ sort_maps => true }, {
        insta::assert_json_snapshot!(schema);
    });
}

/// The schema a model offered generative UI reads.
#[test]
fn the_generative_ui_schema_is_pinned() {
    let schema: serde_json::Value = serde_json::from_str(&present_view_schema(Offer::GenerativeUi))
        .expect("the schema is JSON");
    insta::with_settings!({ sort_maps => true }, {
        insta::assert_json_snapshot!(schema);
    });
}

fn widget(widget: serde_json::Value) -> serde_json::Value {
    json!({ "widgets": [{ "type": "md", "markdown": "Lead-in" }, widget] })
}

/// What a generative widget cannot show says what to change, by its place
/// and by count, never by what it holds.
#[test]
fn a_generative_widget_that_cannot_be_drawn_says_what_to_change() {
    let series = |count: usize| {
        json!(
            (0..count)
                .map(|n| json!({ "name": format!("s{n}"), "values": [1, 2] }))
                .collect::<Vec<_>>()
        )
    };
    let chart = |kind: &str, series: serde_json::Value, extra: serde_json::Value| {
        let mut chart = json!({ "type": "chart", "kind": kind, "title": "T", "labels": ["A", "B"], "series": series });
        chart
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        widget(chart)
    };
    let column = json!({ "label": "C" });
    let option = |name: &str| json!({ "name": name });
    let choice = |label: &str| json!({ "label": label, "reply": "Yes" });
    let step = json!({ "title": "S", "status": "todo" });
    let cases = [
        (
            chart("donut", series(2), json!({})),
            "should give a donut exactly one series",
        ),
        (
            widget(
                json!({ "type": "chart", "kind": "donut", "title": "T", "labels": ["A"], "series": [{ "name": "s", "values": [1] }] }),
            ),
            "should give a donut 2 to 8 labels, one per slice",
        ),
        (
            chart(
                "donut",
                json!([{ "name": "s", "values": [1, -1] }]),
                json!({}),
            ),
            "should give a donut no negative values",
        ),
        (
            chart("donut", series(1), json!({ "goal": 1 })),
            "should not give a donut a goal",
        ),
        (
            chart("line", series(2), json!({ "stacked": true })),
            "should stack only a bar or area chart of two or more series",
        ),
        (
            chart("bar", series(1), json!({ "stacked": true })),
            "should stack only a bar or area chart of two or more series",
        ),
        (
            chart("line", series(1), json!({ "horizontal": true })),
            "should lay only a bar chart horizontally",
        ),
        (
            chart(
                "bar",
                series(1),
                json!({ "format": { "style": "percent", "currency": "USD" } }),
            ),
            r#"should give a currency only with style "currency""#,
        ),
        (
            chart(
                "bar",
                series(1),
                json!({ "format": { "style": "currency", "currency": "dollars" } }),
            ),
            r#"should give the currency as a three-letter ISO 4217 code such as "USD""#,
        ),
        (
            chart(
                "bar",
                series(1),
                json!({ "format": { "style": "number", "decimals": 5 } }),
            ),
            "should be less or equal to 4",
        ),
        (
            widget(json!({ "type": "table", "columns": [], "rows": [["a"]] })),
            "should have one to 8 columns",
        ),
        (
            widget(json!({ "type": "table", "columns": [column], "rows": [] })),
            "should have one to 100 rows",
        ),
        (
            widget(
                json!({ "type": "table", "columns": [column, column], "rows": [["a", 1], ["b"]] }),
            ),
            "should give rows[1] 2 cells, one per column",
        ),
        (
            widget(
                json!({ "type": "table", "columns": [{ "label": "C", "format": { "style": "percent", "unit": "hrs" } }], "rows": [[1]] }),
            ),
            r#"should give a unit only with style "number""#,
        ),
        (
            widget(json!({ "type": "stats", "items": [] })),
            "should have one to 6 items",
        ),
        (
            widget(
                json!({ "type": "stats", "items": [{ "label": "L", "value": 1, "trend": [1] }] }),
            ),
            "should give items[0] a trend of 2 to 60 values, or none",
        ),
        (
            widget(
                json!({ "type": "stats", "items": [{ "label": "L", "value": 1, "progress": 1.5 }] }),
            ),
            "should be less or equal to 1",
        ),
        (
            widget(
                json!({ "type": "stats", "items": [{ "label": "L", "value": 1, "delta": { "value": 1, "format": { "style": "number", "currency": "USD" } } }] }),
            ),
            r#"should give a currency only with style "currency""#,
        ),
        (
            widget(json!({ "type": "comparison", "options": [option("A")] })),
            "should weigh 2 to 4 options",
        ),
        (
            widget(json!({ "type": "comparison", "options": [option("A"), option(" A ")] })),
            "should give every option its own name",
        ),
        (
            widget(
                json!({ "type": "comparison", "options": [{ "name": "A", "recommended": true }, { "name": "B", "recommended": true }] }),
            ),
            "should recommend at most one option",
        ),
        (
            widget(
                json!({ "type": "comparison", "options": [option("A"), { "name": "B", "pros": ["1", "2", "3", "4", "5", "6"] }] }),
            ),
            "should give options[1] at most 8 facts and 5 pros and cons",
        ),
        (
            widget(json!({ "type": "choices", "prompt": "P", "options": [choice("A")] })),
            "should offer 2 to 6 options",
        ),
        (
            widget(
                json!({ "type": "choices", "prompt": "P", "options": [choice("A"), choice("A")] }),
            ),
            "should give every option its own label",
        ),
        (
            widget(
                json!({ "type": "choices", "prompt": "P", "options": [choice("A"), { "label": "B", "reply": " " }] }),
            ),
            "should give options[1] a reply",
        ),
        (
            widget(json!({ "type": "steps", "items": [] })),
            "should have one to 30 items",
        ),
        (
            widget(json!({ "type": "steps", "items": vec![step; 31] })),
            "should have one to 30 items",
        ),
        (
            widget(json!({ "type": "callout", "tone": "loud", "markdown": "M" })),
            "should be one of `info`, `success`, `warning`, `danger`, `tip`",
        ),
    ];
    for (view, problem) in cases {
        assert_eq!(
            crate::decode_offered_view(&view, Offer::GenerativeUi),
            Err(format!("view.widgets[1] {problem}")),
            "{view}"
        );
    }
}

/// A model not offered generative UI reads the schema as it was before it,
/// and one offered it reads every new widget, kind and field.
#[test]
fn only_generative_ui_offers_its_widgets() {
    let names = [
        r#""table""#,
        r#""stats""#,
        r#""comparison""#,
        r#""choices""#,
        r#""callout""#,
        r#""steps""#,
        r#""donut""#,
        r#""area""#,
        r#""stacked""#,
        r#""goal""#,
        r#""summary""#,
        "NumberFormat",
    ];
    let views = present_view_schema(Offer::Views);
    let generative = present_view_schema(Offer::GenerativeUi);
    for name in names {
        assert!(!views.contains(name), "{name}");
        assert!(generative.contains(name), "{name}");
    }
}

/// A problem names the widgets the model was told about: generative UI's
/// only to a model offered them.
#[test]
fn a_problem_names_only_the_widgets_offered() {
    let view = json!({ "widgets": [{ "type": "agenda", "items": [] }] });
    let views = decode_view(&view).unwrap_err();
    let generative = crate::decode_offered_view(&view, Offer::GenerativeUi).unwrap_err();
    assert!(!views.contains("`stats`"), "{views}");
    assert!(generative.contains("`stats`"), "{generative}");
    assert!(generative.contains("`steps`"), "{generative}");
    let chart = json!({ "widgets": [{ "type": "chart", "kind": "pie", "title": "T", "labels": ["A"], "series": [] }] });
    assert_eq!(
        crate::decode_offered_view(&chart, Offer::GenerativeUi),
        Err("view.widgets[0] should be one of `bar`, `line`, `area`, `donut`".to_owned())
    );
}

/// The view passed as the arguments' `{ view }` says to pass the view itself.
#[test]
fn a_wrapped_view_says_to_pass_the_view_itself() {
    let wrapped = json!({ "view": { "widgets": [{ "type": "md", "markdown": "Hi" }] } });
    for offer in [Offer::Views, Offer::GenerativeUi] {
        assert_eq!(
            crate::decode_offered_view(&wrapped, offer),
            Err(
                "view should be the view itself, { title?, widgets }, not wrapped as { view: ... }"
                    .to_owned()
            )
        );
    }
}

/// The schema a model offered generative UI reads is the view itself.
#[test]
fn the_generative_ui_schema_is_the_view_itself() {
    let schema: serde_json::Value =
        serde_json::from_str(&present_view_schema(Offer::GenerativeUi)).unwrap();
    assert_eq!(schema["title"], "PresentView");
    assert_eq!(schema["required"], json!(["widgets"]));
    assert!(schema["properties"]["widgets"].is_object());
    assert!(schema["properties"].get("view").is_none());
}

/// A view sent as JSON text says to pass the object.
#[test]
fn a_view_sent_as_text_says_to_pass_the_object() {
    let text = json!(r#"{"widgets":[]}"#);
    assert_eq!(
        decode_view(&text),
        Err("view should be the view object itself, not a JSON string: pass the object, without JSON.stringify".to_owned())
    );
}

/// A model offered only today's widgets gets the problem it got before
/// generative UI for one of its widgets or chart kinds, wherever it sits, and
/// a model offered generative UI gets the view.
#[test]
fn only_generative_ui_decodes_its_widgets() {
    let classic = "`md`, `timeline`, `list`, `channelMessage`, `events`, `cards`, `tags`, `agentUpdates`, `botCredential`, `chart`, `container`";
    let stats =
        json!({ "widgets": [{ "type": "stats", "items": [{ "label": "A", "value": 1 }] }] });
    let nested = json!({ "widgets": [
        { "type": "md", "markdown": "Hi" },
        { "type": "container", "children": [{ "type": "callout", "tone": "info", "markdown": "Note" }] }
    ] });
    let donut = json!({ "widgets": [{
        "type": "chart", "kind": "donut", "title": "Share", "labels": ["A", "B"],
        "series": [{ "name": "Share", "values": [1, 2] }]
    }] });
    for (view, problem) in [
        (
            &stats,
            format!("view.widgets[0].type should be one of {classic}"),
        ),
        (
            &nested,
            format!("view.widgets[1].children[0].type should be one of {classic}"),
        ),
        (
            &donut,
            "view.widgets[0] should be `bar` or `line`".to_owned(),
        ),
    ] {
        assert_eq!(decode_view(view), Err(problem), "{view}");
        assert!(
            crate::decode_offered_view(view, Offer::GenerativeUi).is_ok(),
            "{view}"
        );
        // A view decoded under generative UI reads back from storage.
        let stored =
            serde_json::to_value(crate::decode_offered_view(view, Offer::GenerativeUi).unwrap())
                .unwrap();
        assert!(serde_json::from_value::<View>(stored).is_ok());
    }
    // The chart's newer fields mean nothing to a model never told of them:
    // ignored, not checked.
    let stacked_line = json!({ "widgets": [{
        "type": "chart", "kind": "line", "title": "T", "labels": ["A"],
        "series": [{ "name": "s", "values": [1] }],
        "stacked": true, "format": { "style": "number", "currency": "usd" }
    }] });
    assert!(decode_view(&stacked_line).is_ok());
    assert!(crate::decode_offered_view(&stacked_line, Offer::GenerativeUi).is_err());
}

/// A choice's reply is sent as the user's own words: one line, bounded, and
/// different for every option. A summary is one bounded line.
#[test]
fn choices_send_distinct_one_line_replies() {
    let choices = |options: serde_json::Value| {
        widget(json!({ "type": "choices", "prompt": "Which?", "options": options }))
    };
    let long = "x".repeat(crate::MAX_REPLY_CHARS + 1);
    let cases = [
        (
            choices(json!([{ "label": "A", "reply": "Yes" }, { "label": "B", "reply": " Yes " }])),
            "should give every option its own reply",
        ),
        (
            choices(
                json!([{ "label": "A", "reply": "Yes\nand share it" }, { "label": "B", "reply": "No" }]),
            ),
            "should give options[0] a reply of one line, at most 300 characters",
        ),
        (
            choices(json!([{ "label": "A", "reply": "Yes" }, { "label": "B", "reply": long }])),
            "should give options[1] a reply of one line, at most 300 characters",
        ),
        (
            widget(
                json!({ "type": "callout", "tone": "info", "markdown": "M", "summary": "s".repeat(crate::MAX_SUMMARY_CHARS + 1) }),
            ),
            "should keep its summary to one sentence of at most 200 characters",
        ),
    ];
    for (view, problem) in cases {
        assert_eq!(
            crate::decode_offered_view(&view, Offer::GenerativeUi),
            Err(format!("view.widgets[1] {problem}")),
            "{view}"
        );
    }
}
