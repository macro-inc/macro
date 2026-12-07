use super::*;

use cache_core::{
    engine::{BeginOptimisticWrite, Engine, NetworkWrite},
    predicate::{ProjectionState, reconciliation::PredicateBaselineEntry},
    store::Storage as _,
};
use cache_turso::TursoStorage;
use serde_json::json;

const VIEWER: &str = "macro|owner@example.com";
const CHAT: &str = "00000000-0000-0000-0000-0000000000c1";

/// The session fields of the web's `SoupAgentSessionFields`, with its alias.
const PAGE: &str = r#"query Soup($input: SoupInput!) {
    user { id soup(input: $input) { nextCursor items {
        __typename id
        ... on GraphqlSoupChat { ownerId projectId createdAt updatedAt }
        ... on GraphqlSoupAgentSession {
            sessionName: name ownerId source visibility ownerFollows archivedAt createdAt updatedAt
        }
    } } }
}"#;
/// What a bundle that does not select `ownerFollows` reads.
const PAGE_WITHOUT_OWNER_FOLLOWS: &str = r#"query Soup($input: SoupInput!) {
    user { id soup(input: $input) { nextCursor items {
        __typename id
        ... on GraphqlSoupAgentSession {
            sessionName: name ownerId source visibility archivedAt createdAt updatedAt
        }
    } } }
}"#;
const ROW: &str = r#"query AgentSessionRow($sessionId: ID!) {
    user { id agentSession(sessionId: $sessionId) {
        __typename id cacheProjection
        sessionName: name ownerId source visibility ownerFollows archivedAt createdAt updatedAt
    } }
}"#;
/// `AgentSessionMentions`: a list that reads some of the inputs.
const MENTIONS: &str = r#"query AgentSessionMentions($input: SoupInput!) {
    user { id soup(input: $input) { items {
        __typename id ... on GraphqlSoupAgentSession { name ownerId createdAt updatedAt }
    } } }
}"#;
const UPDATES: &str = r#"subscription SoupUpdates {
    soupUpdates { __typename ... on SoupUpdated { item {
        __typename id ... on GraphqlSoupAgentSession {
            sessionName: name ownerId source visibility ownerFollows archivedAt createdAt updatedAt
        }
    } } }
}"#;

fn id(n: u128) -> String {
    uuid::Uuid::from_u128(n).to_string()
}

fn key(n: u128) -> RecordKey {
    RecordKey::new(format!("{TYPE}:{}", id(n))).unwrap()
}

fn at(second: u32) -> String {
    format!("2026-01-01T00:00:{second:02}.123456Z")
}

fn session(n: u128, updated: u32, visibility: &str, owner_follows: bool) -> Value {
    json!({"__typename": TYPE, "id": id(n), "sessionName": "s", "ownerId": VIEWER,
        "source": "USER", "visibility": visibility, "ownerFollows": owner_follows,
        "archivedAt": null, "createdAt": at(0), "updatedAt": at(updated)})
}

fn chat(updated: u32) -> Value {
    json!({"__typename": "GraphqlSoupChat", "id": CHAT, "ownerId": VIEWER,
        "projectId": null, "createdAt": at(0), "updatedAt": at(updated)})
}

/// The Agents list's input, as `agentConversationsSoupInput` sends it.
fn agents_list_filters() -> Value {
    let nil = uuid::Uuid::nil().to_string();
    json!({
        "calendarEventFilter": {"literal": {"id": nil}},
        "documentFilter": {"literal": {"id": nil}},
        "projectFilter": {"literal": {"projectId": nil}},
        "chatFilter": {"literal": {"owner": VIEWER}},
        "emailFilter": {"tree": {"literal": {"threadId": nil}}},
        "channelFilter": {"literal": {"channelId": nil}},
        "channelThreadFilter": {"literal": {"channelId": nil}},
        "callFilter": {"literal": {"callId": nil}},
        "crmCompanyFilter": {"literal": {"id": nil}},
        "foreignEntityFilter": {"literal": {"id": nil}},
        "agentSessionFilter": {"and": {
            "left": {"literal": {"include": true}},
            "right": {"and": {
                "left": {"literal": {"owner": VIEWER}},
                "right": {"not": {"literal": {"visibility": "UNLISTED"}}},
            }},
        }},
    })
}

fn agents_list() -> ValidatedIndexQuery {
    let SoupFilterCompileOutcome::Supported(query) =
        compile_current_filter_request(agents_list_filters(), "UPDATED_AT", "DESC", 100).unwrap()
    else {
        panic!("the Agents list compiles");
    };
    query
}

fn page_variables() -> Map<String, Value> {
    json!({"input": {"initial": {"limit": 100, "expand": true, "sortMethod": "UPDATED_AT",
        "filters": agents_list_filters()}}})
    .as_object()
    .unwrap()
    .clone()
}

fn page(items: Vec<Value>, next_cursor: Value) -> Value {
    json!({"user": {"id": VIEWER, "soup": {"items": items, "nextCursor": next_cursor}}})
}

async fn write(
    engine: &mut Engine<TursoStorage>,
    query: &str,
    operation: &str,
    variables: &Map<String, Value>,
    data: &Value,
) {
    let schema = engine.schema_snapshot();
    let core = authoritative_projection_mutations(&schema, query, Some(operation), data).unwrap();
    let response = WriteResponse::new(&schema, query, Some(operation), variables, data);
    let projections = crate::write_passes(engine, &response, true, core)
        .await
        .unwrap();
    engine
        .write_query_with_registration_and_projections(
            None,
            None,
            NetworkWrite {
                query,
                operation_name: Some(operation),
                variables,
                data,
                identity: Some(VIEWER),
                channel: None,
            },
            projections,
        )
        .await
        .unwrap();
}

async fn listed(engine: &mut Engine<TursoStorage>) -> Vec<RecordKey> {
    engine
        .reconcile_predicate_index(&agents_list(), &[])
        .await
        .unwrap()
        .value
        .keys
}

async fn state(engine: &Engine<TursoStorage>, n: u128) -> Option<ProjectionState> {
    engine
        .storage()
        .read_projection_states(&[key(n)])
        .await
        .unwrap()
        .remove(0)
}

#[test]
fn a_page_a_row_read_and_a_push_each_put_a_session_in_the_agents_list() {
    pollster::block_on(async {
        let mut engine = Engine::new(TursoStorage::open_in_memory(VIEWER).unwrap());
        let variables = page_variables();
        write(
            &mut engine,
            PAGE,
            "Soup",
            &variables,
            &page(vec![session(1, 3, "LISTED", true)], Value::Null),
        )
        .await;
        assert_eq!(listed(&mut engine).await, vec![key(1)]);

        // A session created in another client: its row read, then a push.
        let row = json!({"user": {"id": VIEWER, "agentSession": session(2, 5, "LISTED", true)}});
        let row = {
            let mut row = row;
            row["user"]["agentSession"]["cacheProjection"] = Value::Null;
            row
        };
        let variables = json!({"sessionId": id(2)}).as_object().unwrap().clone();
        write(&mut engine, ROW, "AgentSessionRow", &variables, &row).await;
        assert_eq!(listed(&mut engine).await, vec![key(2), key(1)]);

        let pushed = json!({"soupUpdates": [{"__typename": "SoupUpdated",
            "item": session(3, 7, "LISTED", true)}]});
        write(&mut engine, UPDATES, "SoupUpdates", &Map::new(), &pushed).await;
        assert_eq!(listed(&mut engine).await, vec![key(3), key(2), key(1)]);

        // A push that unlists it, or hides it without the owner following
        // it, takes it out.
        for item in [
            session(3, 8, "UNLISTED", true),
            session(3, 8, "HIDDEN", false),
        ] {
            let pushed = json!({"soupUpdates": [{"__typename": "SoupUpdated", "item": item}]});
            write(&mut engine, UPDATES, "SoupUpdates", &Map::new(), &pushed).await;
            assert_eq!(listed(&mut engine).await, vec![key(2), key(1)]);
        }
        // A hidden session its owner follows is listed for them.
        let pushed = json!({"soupUpdates": [{"__typename": "SoupUpdated",
            "item": session(3, 9, "HIDDEN", true)}]});
        write(&mut engine, UPDATES, "SoupUpdates", &Map::new(), &pushed).await;
        assert_eq!(listed(&mut engine).await, vec![key(3), key(2), key(1)]);

        // Another owner's session that reaches this cache (shared with the
        // viewer) is not in the viewer's own list.
        let mut shared = session(4, 10, "LISTED", true);
        shared["ownerId"] = json!("macro|teammate@example.com");
        let pushed = json!({"soupUpdates": [{"__typename": "SoupUpdated", "item": shared}]});
        write(&mut engine, UPDATES, "SoupUpdates", &Map::new(), &pushed).await;
        assert_eq!(listed(&mut engine).await, vec![key(3), key(2), key(1)]);
    });
}

#[test]
fn without_owner_follows_a_session_keeps_its_server_row_and_enters_no_list() {
    pollster::block_on(async {
        let mut engine = Engine::new(TursoStorage::open_in_memory(VIEWER).unwrap());
        let mut item = session(1, 3, "LISTED", true);
        item.as_object_mut().unwrap().remove("ownerFollows");
        write(
            &mut engine,
            PAGE_WITHOUT_OWNER_FOLLOWS,
            "Soup",
            &page_variables(),
            &page(vec![item], Value::Null),
        )
        .await;
        assert!(matches!(
            state(&engine, 1).await,
            Some(ProjectionState::Incomplete {
                kind: ProjectionIncompleteKind::Missing,
                ..
            })
        ));
        assert!(listed(&mut engine).await.is_empty());
        let baseline = [PredicateBaselineEntry {
            record_key: key(1),
            sort_value: 1,
        }];
        let kept = engine
            .reconcile_predicate_index(&agents_list(), &baseline)
            .await
            .unwrap()
            .value;
        assert_eq!(kept.retained_keys, vec![key(1)]);

        // Once a read carries it, a list reading fewer fields patches the
        // facts it has and keeps the session complete.
        write(
            &mut engine,
            PAGE,
            "Soup",
            &page_variables(),
            &page(vec![session(1, 3, "LISTED", true)], Value::Null),
        )
        .await;
        let mentions = page(
            vec![
                json!({"__typename": TYPE, "id": id(1), "name": "s", "ownerId": VIEWER,
                "createdAt": at(0), "updatedAt": at(9)}),
            ],
            Value::Null,
        );
        let variables = json!({"input": {"initial": {"limit": 20, "sortMethod": "UPDATED_AT",
            "filters": {"agentSessionFilter": {"literal": {"include": true}}}}}});
        write(
            &mut engine,
            MENTIONS,
            "AgentSessionMentions",
            variables.as_object().unwrap(),
            &mentions,
        )
        .await;
        let Some(ProjectionState::Complete(document)) = state(&engine, 1).await else {
            panic!("a partial read keeps the session complete");
        };
        assert!(document.sort_facts.contains(&IntegerFact {
            attribute: vocabulary::updated_at(),
            value: utc_timestamp_micros(graphql_timestamp(&json!(at(9))).unwrap()),
        }));
        assert_eq!(listed(&mut engine).await, vec![key(1)]);
    });
}

#[test]
fn a_deletion_removes_the_session() {
    let deletion = json!({"soupUpdates": [{"__typename": "GraphqlCacheDeletion",
        "graphqlTypeName": TYPE, "entityId": id(1)}]});
    assert!(matches!(
        crate::optimistic_projection_mutations(&deletion, 0).as_slice(),
        [OptimisticProjectionMutation::Delete { record_key, partition, .. }]
            if record_key == &key(1) && partition == &facts::partition()
    ));

    pollster::block_on(async {
        let mut engine = Engine::new(TursoStorage::open_in_memory(VIEWER).unwrap());
        write(
            &mut engine,
            PAGE,
            "Soup",
            &page_variables(),
            &page(vec![session(1, 3, "LISTED", true)], Value::Null),
        )
        .await;
        engine
            .delete_keys_with_projections(
                &[cache_core::value::EntityKey::entity(
                    TYPE,
                    &[id(1).as_str()],
                )],
                &[key(1)],
            )
            .await
            .unwrap();
        assert!(listed(&mut engine).await.is_empty());
    });
}

#[test]
fn an_optimistic_archive_keeps_a_session_the_list_matched_locally() {
    pollster::block_on(async {
        let mut engine = Engine::new(TursoStorage::open_in_memory(VIEWER).unwrap());
        // Entered from a push, so no server page holds it.
        let pushed = json!({"soupUpdates": [{"__typename": "SoupUpdated",
            "item": session(1, 3, "LISTED", true)}]});
        write(&mut engine, UPDATES, "SoupUpdates", &Map::new(), &pushed).await;
        assert_eq!(listed(&mut engine).await, vec![key(1)]);

        // The web archives through REST; an optimistic layer over the
        // session's record is what a future optimistic archive would write.
        let query = r#"query Archive($sessionId: ID!) { user { id agentSession(sessionId: $sessionId) {
            __typename id archivedAt archivedBy
        } } }"#;
        let variables = json!({"sessionId": id(1)}).as_object().unwrap().clone();
        let data = json!({"user": {"id": VIEWER, "agentSession": {"__typename": TYPE,
            "id": id(1), "archivedAt": at(4), "archivedBy": "USER"}}});
        let mutations = crate::optimistic_projection_mutations(&data, 1);
        assert!(matches!(
            mutations.as_slice(),
            [OptimisticProjectionMutation::Patch { exact, sorts, .. }]
                if exact.is_empty() && sorts.is_empty()
        ));
        let mutations = crate::properties::augment_optimistic(
            &engine.schema_snapshot(),
            engine.storage(),
            query,
            Some("Archive"),
            &variables,
            &data,
            mutations,
        )
        .await
        .unwrap();
        engine
            .begin_optimistic_write_with_projections(
                None,
                BeginOptimisticWrite {
                    client_metadata: None,
                    task_dependency_recipe: None,
                    uuid: "00000000-0000-0000-0000-000000002000",
                    query,
                    operation_name: Some("Archive"),
                    variables: &variables,
                    data: &data,
                    link_patches: &[],
                    revalidations: &[],
                    created_at_ms: 1,
                    identity_bindings: &[],
                },
                mutations,
            )
            .await
            .unwrap();
        assert_eq!(listed(&mut engine).await, vec![key(1)]);
    });
}

#[test]
fn a_first_page_marks_dirty_only_the_sessions_it_proves_missing() {
    pollster::block_on(async {
        let mut engine = Engine::new(TursoStorage::open_in_memory(VIEWER).unwrap());
        let pushed = json!({"soupUpdates": [
            {"__typename": "SoupUpdated", "item": session(1, 7, "LISTED", true)},
            {"__typename": "SoupUpdated", "item": session(2, 9, "LISTED", true)},
            {"__typename": "SoupUpdated", "item": session(3, 2, "LISTED", true)},
        ]});
        write(&mut engine, UPDATES, "SoupUpdates", &Map::new(), &pushed).await;
        assert_eq!(listed(&mut engine).await, vec![key(2), key(1), key(3)]);

        // The server's first page runs from session 2 (at 9) to a chat updated
        // at 5: session 1 (at 7) was deleted while this client missed it;
        // session 3 (at 2) sorts past the page, so the page says nothing
        // about it.
        write(
            &mut engine,
            PAGE,
            "Soup",
            &page_variables(),
            &page(vec![session(2, 9, "LISTED", true), chat(5)], json!("next")),
        )
        .await;
        assert!(matches!(
            state(&engine, 1).await,
            Some(ProjectionState::Incomplete {
                kind: ProjectionIncompleteKind::Dirty,
                ..
            })
        ));
        assert!(matches!(
            state(&engine, 3).await,
            Some(ProjectionState::Complete(_))
        ));
        assert_eq!(listed(&mut engine).await, vec![key(2), key(3)]);
        assert!(
            engine
                .storage()
                .get_batch(&[cache_core::value::EntityKey::entity(
                    TYPE,
                    &[id(1).as_str()]
                )])
                .await
                .unwrap()[0]
                .is_some(),
            "repair leaves the record itself"
        );
    });
}

#[test]
fn a_first_page_from_a_lagging_replica_keeps_a_newer_pushed_session() {
    pollster::block_on(async {
        let mut engine = Engine::new(TursoStorage::open_in_memory(VIEWER).unwrap());
        // A session created elsewhere reaches this client by a push (read
        // from the primary) at 5.
        let pushed = json!({"soupUpdates": [
            {"__typename": "SoupUpdated", "item": session(1, 5, "LISTED", true)},
        ]});
        write(&mut engine, UPDATES, "SoupUpdates", &Map::new(), &pushed).await;

        // A first page read from a replica that has not seen it yet: its
        // newest row is older than the pushed session.
        write(
            &mut engine,
            PAGE,
            "Soup",
            &page_variables(),
            &page(vec![session(2, 1, "LISTED", true)], Value::Null),
        )
        .await;
        assert!(matches!(
            state(&engine, 1).await,
            Some(ProjectionState::Complete(_))
        ));
        assert_eq!(listed(&mut engine).await, vec![key(1), key(2)]);
    });
}

#[test]
fn a_field_no_input_names_never_changes_a_session_document() {
    // What keeps session documents complete through a schema change that
    // removes a field they do not read.
    let schema = cache_core::meta::bundled_schema_ref();
    let object = session(1, 3, "HIDDEN", true);
    let mut object = object.as_object().unwrap().clone();
    object.remove("sessionName");
    let project = |object: &Map<String, Value>| authoritative(key(1), object);
    let document = project(&object).unwrap();
    assert!(matches!(document, ProjectionMutation::Replace(_)));
    let inputs = crate::projection_inputs();
    let read = inputs
        .fields()
        .filter(|(owner, _)| *owner == TYPE)
        .map(|(_, field)| field)
        .collect::<std::collections::BTreeSet<_>>();
    let mut checked = 0;
    for field in &schema.type_meta(TYPE).unwrap().fields {
        if read.contains(field.name.as_str()) {
            continue;
        }
        for value in [Value::Null, json!(at(9)), json!(1), json!(true), json!([])] {
            let mut changed = object.clone();
            changed.insert(field.name.clone(), value);
            assert_eq!(project(&changed), Ok(document.clone()), "{}", field.name);
            checked += 1;
        }
    }
    assert!(checked > 50, "{checked}");
}
