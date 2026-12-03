use super::*;

const OWNER: &str = "macro|owner@example.com";
const LISTED: &str = "00000000-0000-0000-0000-0000000000a1";
const CREATED: &str = "00000000-0000-0000-0000-0000000000a2";
const PUSHED: &str = "00000000-0000-0000-0000-0000000000a3";
const HIDDEN_FOLLOWED: &str = "00000000-0000-0000-0000-0000000000a4";
const HIDDEN: &str = "00000000-0000-0000-0000-0000000000a5";
const UNLISTED: &str = "00000000-0000-0000-0000-0000000000a6";
const TEAMMATES: &str = "00000000-0000-0000-0000-0000000000a7";
const SESSION_FIELDS: &str =
    "sessionName: name ownerId source visibility ownerFollows archivedAt createdAt updatedAt";

fn key(id: &str) -> String {
    format!("GraphqlSoupAgentSession:{id}")
}

fn session(id: &str, updated: &str) -> serde_json::Value {
    serde_json::json!({"__typename": "GraphqlSoupAgentSession", "id": id,
        "sessionName": "s", "ownerId": OWNER, "source": "USER", "visibility": "LISTED",
        "ownerFollows": false, "archivedAt": null,
        "createdAt": "2026-01-01T00:00:00Z", "updatedAt": updated})
}

/// A session with these fields changed.
fn session_with(id: &str, updated: &str, fields: serde_json::Value) -> serde_json::Value {
    let mut session = session(id, updated);
    for (field, value) in fields.as_object().unwrap() {
        session[field] = value.clone();
    }
    session
}

/// The Agents list's filters, as `agentConversationsSoupInput` sends them.
fn agents_list_filters() -> serde_json::Value {
    let nil = "00000000-0000-0000-0000-000000000000";
    serde_json::json!({
        "calendarEventFilter": {"literal": {"id": nil}},
        "documentFilter": {"literal": {"id": nil}},
        "projectFilter": {"literal": {"projectId": nil}},
        "chatFilter": {"literal": {"owner": OWNER}},
        "emailFilter": {"tree": {"literal": {"threadId": nil}}},
        "channelFilter": {"literal": {"channelId": nil}},
        "channelThreadFilter": {"literal": {"channelId": nil}},
        "callFilter": {"literal": {"callId": nil}},
        "crmCompanyFilter": {"literal": {"id": nil}},
        "foreignEntityFilter": {"literal": {"id": nil}},
        "agentSessionFilter": {"and": {
            "left": {"literal": {"include": true}},
            "right": {"and": {
                "left": {"literal": {"owner": OWNER}},
                "right": {"not": {"literal": {"visibility": "UNLISTED"}}},
            }},
        }},
    })
}

/// A session created in another client reaches a mounted Agents list from
/// its row read and from a pushed patch, through the real browser engine,
/// with no second read of the list. A hidden session joins only when its
/// owner follows it; unlisted sessions and another owner's do not.
#[wasm_bindgen_test(async)]
async fn sessions_written_after_the_first_page_join_the_agents_list() {
    const SCOPE: &str = "cache-wasm-agents-list";
    let engine = fresh_engine(SCOPE).await;
    let page = format!(
        "query Soup($input: SoupInput!) {{ user {{ id soup(input: $input) {{ nextCursor items {{
            __typename id ... on GraphqlSoupAgentSession {{ {SESSION_FIELDS} }}
        }} }} }} }}"
    );
    resolved(engine.write_query(
        write_context(None),
        page,
        Some("Soup".into()),
        js(
            serde_json::json!({"input": {"initial": {"limit": 100, "expand": true,
            "sortMethod": "UPDATED_AT", "filters": agents_list_filters()}}}),
        ),
        js(
            serde_json::json!({"user": {"id": OWNER, "soup": {"nextCursor": null,
            "items": [session(LISTED, "2026-01-01T00:00:01Z")]}}}),
        ),
        Some(OWNER.into()),
    ))
    .await;
    let request = serde_json::json!({
        "filters": agents_list_filters(),
        "sortMethod": "UPDATED_AT",
        "sortDirection": "DESC",
        "limit": 100,
        "baseline": [{"key": key(LISTED), "sortTimestamp": "2026-01-01T00:00:01Z"}],
    });
    let listed: serde_json::Value =
        from_js(resolved(engine.entity_filter(js(request.clone()))).await);
    assert_eq!(listed["kind"], "reconciled");
    assert_eq!(listed["keys"], serde_json::json!([key(LISTED)]));
    assert_eq!(listed["retainedKeys"], serde_json::json!([]));

    let mut row = session(CREATED, "2026-01-01T00:00:02Z");
    row["cacheProjection"] = serde_json::Value::Null;
    resolved(engine.write_query(
        write_context(None),
        format!(
            "query AgentSessionRow($sessionId: ID!) {{ user {{ id agentSession(sessionId: $sessionId) {{
                __typename id cacheProjection {SESSION_FIELDS}
            }} }} }}"
        ),
        Some("AgentSessionRow".into()),
        js(serde_json::json!({"sessionId": CREATED})),
        js(serde_json::json!({"user": {"id": OWNER, "agentSession": row}})),
        Some(OWNER.into()),
    ))
    .await;
    resolved(engine.write_query(
        write_context(None),
        format!(
            "subscription SoupUpdates {{ soupUpdates {{ __typename ... on SoupUpdated {{ item {{
                __typename id ... on GraphqlSoupAgentSession {{ {SESSION_FIELDS} }}
            }} }} }} }}"
        ),
        Some("SoupUpdates".into()),
        js(serde_json::json!({})),
        js(
            serde_json::json!({"soupUpdates": [
                {"__typename": "SoupUpdated", "item": session(PUSHED, "2026-01-01T00:00:03Z")},
                {"__typename": "SoupUpdated", "item": session_with(HIDDEN_FOLLOWED,
                    "2026-01-01T00:00:04Z", serde_json::json!({"visibility": "HIDDEN", "ownerFollows": true}))},
                {"__typename": "SoupUpdated", "item": session_with(HIDDEN,
                    "2026-01-01T00:00:05Z", serde_json::json!({"visibility": "HIDDEN"}))},
                {"__typename": "SoupUpdated", "item": session_with(UNLISTED,
                    "2026-01-01T00:00:06Z", serde_json::json!({"visibility": "UNLISTED"}))},
                {"__typename": "SoupUpdated", "item": session_with(TEAMMATES,
                    "2026-01-01T00:00:07Z", serde_json::json!({"ownerId": "macro|teammate@example.com"}))},
            ]}),
        ),
        None,
    ))
    .await;

    let listed: serde_json::Value = from_js(resolved(engine.entity_filter(js(request))).await);
    assert_eq!(
        listed["keys"],
        serde_json::json!([key(HIDDEN_FOLLOWED), key(PUSHED), key(CREATED), key(LISTED)])
    );
    close_and_destroy(&engine, SCOPE).await;
}
