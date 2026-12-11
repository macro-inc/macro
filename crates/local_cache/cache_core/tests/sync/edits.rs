//! A page the server read before an edit, applied after the edit's
//! confirmation, keeps the edited records as the edit left them.

use super::*;
use cache_core::engine::BeginOptimisticWrite;
use cache_core::queue::{MutationClaimRequest, MutationClaimToken, MutationId};
use cache_core::value::CacheValue;

const MAIL: &str = "query SoupMailBackfill($input: SoupInput!) { user { id soup(input: $input) { items { __typename id ... on GraphqlSoupEmailThread { inboxVisible isRead } } nextCursor } } }";
const ARCHIVE: &str = include_str!(
    "../../../../../apps/web/src/lib/service-clients/service-storage/graphql/email-archive-state.graphql"
);

fn mail_plan() -> Plan {
    args(vec![lane(
        "email-older",
        MAIL,
        "soup",
        json!({"kind": "hydrate", "members": true}),
    )])
}

fn thread_key(n: u128) -> EntityKey<'static> {
    EntityKey::entity("GraphqlSoupEmailThread", &[&id(n)])
}

/// A page of threads, each in the inbox and unread, as the server read them.
fn mail_page(page: u64, ids: &[u128]) -> Json {
    let items = ids
        .iter()
        .map(|n| {
            json!({
                "__typename": "GraphqlSoupEmailThread",
                "id": id(*n),
                "inboxVisible": true,
                "isRead": false,
            })
        })
        .collect::<Vec<_>>();
    json!({
        "type": "page",
        "lane": "email-older",
        "page": page,
        "variables": {"input": {"initial": {"limit": 500}}},
        "response": {"data": {"user": {"id": "viewer", "soup": {"items": items, "nextCursor": null}}}},
        "items": ids.len(),
        "resume": null,
    })
}

fn archive_variables(n: u128) -> serde_json::Map<String, Json> {
    json!({"input": {"threadId": id(n), "archived": true}})
        .as_object()
        .unwrap()
        .clone()
}

fn archived(n: u128) -> Json {
    json!({"setEmailThreadArchived": {"__typename": "GraphqlSoupEmailThread", "id": id(n), "inboxVisible": false}})
}

/// Marks thread `n` done: an optimistic archive, still pending.
async fn mark_done(engine: &mut Engine<InMemoryStorage>, n: u128, uuid: &str) -> MutationId {
    engine
        .begin_optimistic_write(
            None,
            BeginOptimisticWrite {
                client_metadata: None,
                identity_bindings: &[],
                uuid,
                query: ARCHIVE,
                operation_name: Some("SetEmailThreadArchived"),
                variables: &archive_variables(n),
                data: &archived(n),
                link_patches: &[],
                task_dependency_recipe: None,
                revalidations: &[],
                created_at_ms: 0,
            },
        )
        .await
        .unwrap()
        .0
}

/// The server confirms the pending archive of thread `n`.
async fn confirm(engine: &mut Engine<InMemoryStorage>, mutation: MutationId, n: u128) {
    let claimed = engine
        .claim_next_mutation(MutationClaimRequest {
            owner: "test".into(),
            now_ms: 10,
            lease_expires_at_ms: 1010,
        })
        .await
        .unwrap()
        .unwrap();
    engine
        .commit_optimistic_write(
            mutation,
            MutationClaimToken {
                owner: "test".into(),
                generation: claimed.lease_generation,
            },
            ARCHIVE,
            Some("SetEmailThreadArchived"),
            &archive_variables(n),
            &archived(n),
        )
        .await
        .unwrap();
}

/// What the cache holds as thread `n`'s `inboxVisible`.
async fn in_inbox(engine: &Engine<InMemoryStorage>, n: u128) -> Option<bool> {
    let record = engine
        .storage()
        .get_batch(&[thread_key(n)])
        .await
        .unwrap()
        .remove(0)?;
    match record.fields.get("inboxVisible") {
        Some(CacheValue::Bool(visible)) => Some(*visible),
        _ => None,
    }
}

/// Seeds threads 1 and 2 in the inbox through a run of their own.
async fn seeded() -> Engine<InMemoryStorage> {
    let mut engine = Engine::new(InMemoryStorage::new());
    let mut run = start(&mut engine, &mail_plan()).await;
    run_stream(&mut engine, &mut run, &ndjson(&[mail_page(0, &[1, 2])]))
        .await
        .unwrap();
    engine
}

#[test]
fn a_page_read_before_a_confirmed_edit_leaves_the_edited_thread_as_the_edit_left_it() {
    block_on(async {
        let mut engine = seeded().await;
        let mut run = start(&mut engine, &mail_plan()).await;
        // The user marks thread 1 done while the server reads the page.
        let done = mark_done(&mut engine, 1, "11111111-1111-4111-8111-111111111111").await;
        confirm(&mut engine, done, 1).await;
        assert_eq!(in_inbox(&engine, 1).await, Some(false));

        let applied = run_stream(
            &mut engine,
            &mut run,
            &ndjson(&[mail_page(0, &[1, 2]), lane_done("email-older", 1, 2)]),
        )
        .await
        .unwrap();

        assert!(matches!(
            applied.first(),
            Some(SyncApplied::Hydrated { .. })
        ));
        assert_eq!(in_inbox(&engine, 1).await, Some(false));
        assert_eq!(in_inbox(&engine, 2).await, Some(true));
        // The page still counts, and the thread is still the lane's member.
        let state = engine.sync_lane_states().await.unwrap();
        assert!(state[0].completed_at.is_some());
    });
}

#[test]
fn a_page_applied_while_an_edit_is_pending_does_not_undo_an_earlier_confirmed_one() {
    block_on(async {
        let mut engine = seeded().await;
        let mut run = start(&mut engine, &mail_plan()).await;
        let first = mark_done(&mut engine, 1, "11111111-1111-4111-8111-111111111111").await;
        confirm(&mut engine, first, 1).await;
        // Thread 2's edit is still on its way: the page takes the general write.
        mark_done(&mut engine, 2, "22222222-2222-4222-8222-222222222222").await;

        run_stream(&mut engine, &mut run, &ndjson(&[mail_page(0, &[1, 2])]))
            .await
            .unwrap();

        assert_eq!(in_inbox(&engine, 1).await, Some(false));
    });
}

#[test]
fn an_edit_between_two_runs_is_held_by_the_next_and_written_after_it_completes() {
    block_on(async {
        let mut engine = seeded().await;
        // Between two streams, the user marks thread 1 done.
        let done = mark_done(&mut engine, 1, "11111111-1111-4111-8111-111111111111").await;
        confirm(&mut engine, done, 1).await;

        // The next stream can read a replica that has not seen the edit yet.
        let mut run = start(&mut engine, &mail_plan()).await;
        let stream = ndjson(&[
            mail_page(0, &[1]),
            lane_done("email-older", 1, 1),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();
        assert_eq!(in_inbox(&engine, 1).await, Some(false));

        // That run completed after the edit, so the one after it writes what
        // the server read: the thread came back (new mail, or another device).
        let mut run = start(&mut engine, &mail_plan()).await;
        run_stream(&mut engine, &mut run, &ndjson(&[mail_page(0, &[1])]))
            .await
            .unwrap();
        assert_eq!(in_inbox(&engine, 1).await, Some(true));
    });
}

#[test]
fn a_post_denial_run_cannot_undo_a_confirmed_edit_refetched_after_the_clear() {
    block_on(async {
        let mut engine = seeded().await;
        let mut old_run = start(&mut engine, &mail_plan()).await;
        let done = mark_done(&mut engine, 1, "11111111-1111-4111-8111-111111111111").await;
        confirm(&mut engine, done, 1).await;
        assert_eq!(in_inbox(&engine, 1).await, Some(false));
        let authority = engine.current_authority("profile").await.unwrap();
        engine
            .transition_authority(
                "profile",
                authority.generation,
                "team:denied".into(),
                true,
                |_, _| {},
            )
            .await
            .unwrap();
        assert_eq!(in_inbox(&engine, 1).await, None);
        assert!(matches!(
            run_stream(&mut engine, &mut old_run, &ndjson(&[mail_page(0, &[1])])).await,
            Err(SyncWriteError::Stream(SyncStreamError::Superseded))
        ));

        // A fresh, authorized screen read restores the confirmed edit. Query
        // responses add no edit fence of their own, unlike mutation responses.
        let mut fresh = mail_page(0, &[1]);
        fresh["response"]["data"]["user"]["soup"]["items"][0]["inboxVisible"] = json!(false);
        engine
            .write_query(
                None,
                MAIL,
                Some("SoupMailBackfill"),
                fresh["variables"].as_object().unwrap(),
                &fresh["response"]["data"],
                None,
            )
            .await
            .unwrap();
        assert_eq!(in_inbox(&engine, 1).await, Some(false));

        // This run starts under the new authority, so the generation check
        // admits it, but its replica can still lag the edit made before denial.
        let mut run = start(&mut engine, &mail_plan()).await;
        let stale = ndjson(&[
            mail_page(0, &[1]),
            lane_done("email-older", 1, 1),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stale).await.unwrap();
        assert_eq!(in_inbox(&engine, 1).await, Some(false));

        // The carried fence still releases at the normal boundary. A later
        // run can publish a subsequent server change, such as new mail.
        let mut next = start(&mut engine, &mail_plan()).await;
        run_stream(&mut engine, &mut next, &ndjson(&[mail_page(0, &[1])]))
            .await
            .unwrap();
        assert_eq!(in_inbox(&engine, 1).await, Some(true));
    });
}

#[test]
fn records_the_host_invalidates_keep_their_state_against_the_run_begun_before() {
    block_on(async {
        let mut engine = seeded().await;
        let mut run = start(&mut engine, &mail_plan()).await;
        // The host moved thread 1 to Trash through REST, read it back, and
        // invalidated it.
        engine
            .write_query(
                None,
                MAIL,
                Some("SoupMailBackfill"),
                &json!({"input": {"initial": {"limit": 1}}})
                    .as_object()
                    .unwrap()
                    .clone(),
                &json!({"user": {"id": "viewer", "soup": {"items": [{
                    "__typename": "GraphqlSoupEmailThread", "id": id(1),
                    "inboxVisible": false, "isRead": false,
                }], "nextCursor": null}}}),
                None,
            )
            .await
            .unwrap();
        engine.invalidate_keys([&thread_key(1)]).unwrap();

        run_stream(
            &mut engine,
            &mut run,
            &ndjson(&[
                mail_page(0, &[1, 2]),
                lane_done("email-older", 1, 2),
                end("complete"),
            ]),
        )
        .await
        .unwrap();
        assert_eq!(in_inbox(&engine, 1).await, Some(false));

        // A run begun after the edit holds it too, until it completes.
        let complete = ndjson(&[mail_page(0, &[1]), end("complete")]);
        let mut next = start(&mut engine, &mail_plan()).await;
        run_stream(&mut engine, &mut next, &complete).await.unwrap();
        assert_eq!(in_inbox(&engine, 1).await, Some(false));
        let mut after = start(&mut engine, &mail_plan()).await;
        run_stream(&mut engine, &mut after, &complete)
            .await
            .unwrap();
        assert_eq!(in_inbox(&engine, 1).await, Some(true));
    });
}

#[test]
fn records_the_server_reports_deleted_stay_deleted_against_the_run_begun_before() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let mut seed = start(&mut engine, &mail_plan()).await;
        run_stream(&mut engine, &mut seed, &ndjson(&[mail_page(0, &[1, 2])]))
            .await
            .unwrap();
        let mut run = start(&mut engine, &mail_plan()).await;
        engine
            .delete_reported_keys(&[thread_key(1)], Vec::new())
            .await
            .unwrap();

        // A page read before the deletion.
        run_stream(
            &mut engine,
            &mut run,
            &ndjson(&[
                mail_page(0, &[1, 2]),
                lane_done("email-older", 1, 2),
                end("complete"),
            ]),
        )
        .await
        .unwrap();
        assert_eq!(
            present(&engine, &[thread_key(1), thread_key(2)]).await,
            [false, true]
        );
    });
}

#[test]
fn records_a_rest_edit_fences_keep_their_state_against_the_run_begun_before() {
    block_on(async {
        let mut engine = seeded().await;
        let mut run = start(&mut engine, &mail_plan()).await;
        engine
            .write_query(
                None,
                MAIL,
                Some("SoupMailBackfill"),
                &json!({"input": {"initial": {"limit": 1}}})
                    .as_object()
                    .unwrap()
                    .clone(),
                &json!({"user": {"id": "viewer", "soup": {"items": [{
                    "__typename": "GraphqlSoupEmailThread", "id": id(1),
                    "inboxVisible": false, "isRead": false,
                }], "nextCursor": null}}}),
                None,
            )
            .await
            .unwrap();
        engine.fence_sync_records([&thread_key(1)]);

        run_stream(&mut engine, &mut run, &ndjson(&[mail_page(0, &[1, 2])]))
            .await
            .unwrap();
        assert_eq!(in_inbox(&engine, 1).await, Some(false));
    });
}

#[test]
fn an_edit_before_the_first_run_fences_nothing() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        // No run has begun: with the streamed sync off the fence keeps nothing.
        engine.fence_sync_records([&thread_key(1)]);
        let mut run = start(&mut engine, &mail_plan()).await;
        run_stream(&mut engine, &mut run, &ndjson(&[mail_page(0, &[1])]))
            .await
            .unwrap();

        assert_eq!(in_inbox(&engine, 1).await, Some(true));
    });
}

#[test]
fn a_listing_read_before_an_edit_keeps_the_record_the_edit_restored() {
    block_on(async {
        let mut engine = Engine::new(InMemoryStorage::new());
        let mut run = start(
            &mut engine,
            &args(vec![lane(
                "tasks",
                TASKS,
                "soup",
                json!({"kind": "hydrate", "members": true}),
            )]),
        )
        .await;
        let stream = ndjson(&[
            soup_page("tasks", 0, &[1, 2, 3], None),
            lane_done("tasks", 1, 3),
            end("complete"),
        ]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();

        let plan = args(vec![lane(
            "tasks-ids",
            TASK_IDS,
            "soup",
            json!({"kind": "membership", "scopes": ["tasks"], "refetch": true}),
        )]);
        let mut run = start(&mut engine, &plan).await;
        // The server lists before the user restores task 2; the edit is
        // confirmed before the listing is applied.
        engine.fence_sync_records([&task_key(2)]);
        let mut ids_page = soup_page("tasks-ids", 0, &[1, 3], None);
        for item in ids_page["response"]["data"]["user"]["soup"]["items"]
            .as_array_mut()
            .unwrap()
        {
            item.as_object_mut().unwrap().remove("name");
        }
        let stream = ndjson(&[ids_page, lane_done("tasks-ids", 1, 2), end("complete")]);
        run_stream(&mut engine, &mut run, &stream).await.unwrap();

        assert_eq!(
            present(&engine, &[task_key(1), task_key(2), task_key(3)]).await,
            [true, true, true]
        );
    });
}
