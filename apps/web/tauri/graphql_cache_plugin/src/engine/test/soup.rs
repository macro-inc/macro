use super::*;
use cache_turso::TursoFileDatabase;
use predicate_index::RecordKey;
use serde_json::{Value, json};
use soup_filter_projection::{
    MailCacheProjectionFacts, SoupCacheProjectionSupplement, encode_cache_projection_supplement,
};

const VIEWER: &str = "macro|native@example.com";
const MAIL: &str = include_str!("mail.graphql");
const PARTIAL: &str = include_str!("partial-mail.graphql");
const ROWS: &[u16] = &[4, 6, 8, 9, 10, 12];
const TIMESTAMP: &str = "2025-01-04T00:00:00Z";
const TIMESTAMP_MICROS: i64 = 1_735_948_800_000_000;

fn id(n: u16) -> String {
    format!("00000000-0000-0000-0000-{n:012}")
}
fn key(n: u16) -> String {
    format!("GraphqlSoupEmailThread:{}", id(n))
}

fn preview(n: u16, offset: u16) -> Value {
    json!({"id": id(n + offset), "subject": format!("Mail {n}"), "snippet": "preview",
        "isDraft": offset == 2000, "senderEmail": null, "senderName": null, "senderPhotoUrl": null})
}

fn row(n: u16) -> Value {
    let capsule = encode_cache_projection_supplement(&SoupCacheProjectionSupplement::mail(
        RecordKey::new(key(n)).unwrap(),
        MailCacheProjectionFacts::new(
            Some(TIMESTAMP_MICROS),
            n.is_multiple_of(4).then_some(TIMESTAMP_MICROS),
            false,
            false,
        ),
    ))
    .unwrap();
    json!({
        "__typename": "GraphqlSoupEmailThread", "id": id(n), "name": format!("Mail {n}"),
        "ownerId": VIEWER, "linkId": id(1000), "isRead": n.is_multiple_of(4),
        "inboxVisible": n.is_multiple_of(2), "isSignal": n.is_multiple_of(3), "isFavorited": false,
        "cacheProjection": capsule, "latestInboundMessageTs": TIMESTAMP, "reminderReturnedAt": null, "updatedAt": TIMESTAMP, "properties": [],
        "latestNonSpamMessageTs": TIMESTAMP, "latestOutboundMessageTs": null,
        "mailAllPreview": preview(n, 1000),
        "mailDraftPreview": n.is_multiple_of(3).then(|| preview(n, 2000)),
        "mailSentPreview": n.is_multiple_of(4).then(|| preview(n, 3000)),
    })
}

fn seed() -> Value {
    json!({"user": {"id": VIEWER, "emailLinks": [{"id": id(1000)}], "soup": {
        "items": ROWS.iter().copied().map(row).collect::<Vec<_>>(), "nextCursor": null,
    }}})
}

fn filters() -> Value {
    let nil = id(0);
    json!({
        "documentFilter": {"literal": {"id": nil}},
        "projectFilter": {"literal": {"projectId": nil}},
        "chatFilter": {"literal": {"chatId": nil}},
        "calendarEventFilter": {"literal": {"id": nil}},
        "channelFilter": {"literal": {"channelId": nil}},
        "channelThreadFilter": {"literal": {"channelId": nil}},
        "crmContactFilter": {"literal": {"id": nil}},
        "agentSessionFilter": {"literal": {"id": nil}},
        "callFilter": {"literal": {"callId": nil}},
        "crmCompanyFilter": {"literal": {"id": nil}},
        "foreignEntityFilter": {"literal": {"id": nil}},
    })
}

fn request(
    view: &str,
    importance: Option<bool>,
    limit: u16,
    cursor: Option<&str>,
) -> EntityFilterRequest {
    let mut filters = filters();
    if let Some(importance) = importance {
        filters["emailFilter"] = json!({"tree": {"literal": {"importance": importance}}});
    }
    serde_json::from_value(json!({"filters": filters, "sortMethod": "UPDATED_AT",
        "sortDirection": "DESC", "limit": limit, "mail": {"view": view, "cursor": cursor}}))
    .unwrap()
}

fn evaluate(handle: &EngineHandle, request: EntityFilterRequest) -> Value {
    serde_json::to_value(block_on(handle.entity_filter(request)).unwrap()).unwrap()
}

fn keys(page: &Value) -> Vec<String> {
    assert_eq!(page["kind"], "mail-page", "{page}");
    serde_json::from_value(page["keys"].clone()).unwrap()
}

fn hydrate(handle: &EngineHandle) {
    let result = block_on(handle.hydrate_query(
        MAIL.into(),
        Some("NativeMailBackfill".into()),
        Variables::new(),
        seed(),
        Some(VIEWER.into()),
        None,
    ))
    .unwrap();
    assert_eq!(
        result.data,
        Some(json!({"user": {"soup": {"nextCursor": null}}}))
    );
}

fn patch(viewer: &str, n: u16, inbox: bool) -> Value {
    json!({"user": {"id": viewer, "emailLinks": [{"id": id(1000)}], "soup": {"items": [{
        "__typename": "GraphqlSoupEmailThread", "id": id(n), "isRead": true, "inboxVisible": inbox,
    }]}}})
}

fn write_data(
    handle: &EngineHandle,
    query: &str,
    data: Value,
    identity: Option<&str>,
) -> WriteResultWire {
    block_on(handle.write(WriteRequest {
        origin_op_id: None,
        registration: None,
        query: query.into(),
        operation_name: None,
        variables: Variables::new(),
        data,
        identity: identity.map(str::to_owned),
    }))
    .unwrap()
}

#[test]
fn native_live_query_returns_field_deltas_from_the_shared_engine() {
    let handle = spawn_handle();
    let project_key = format!("GraphqlSoupProject:{}", id(100));
    let project_data = |favorite| {
        json!({"user": {"id": VIEWER, "soup": {
            "items": [{"__typename": "GraphqlSoupProject", "id": id(100), "cacheProjection": null,
                "ownerId": VIEWER, "parentId": null, "createdAt": TIMESTAMP, "updatedAt": TIMESTAMP,
                "notifications": [], "properties": [], "isFavorited": favorite}],
        }}})
    };
    write_data(
        &handle,
        include_str!("project.graphql"),
        project_data(false),
        Some(VIEWER),
    );
    let mut filters = filters();
    filters["emailFilter"] = json!({"tree": {"literal": {"threadId": id(0)}}});
    filters["projectFilter"] = json!({"literal": {"projectIdSelf": id(100)}});
    let live_request = |since: Option<&str>| {
        serde_json::from_value(json!({
        "filters": filters, "sortMethod": "UPDATED_AT", "sortDirection": "DESC", "limit": 20,
        "baseline": [{"key":project_key, "sortTimestamp":TIMESTAMP}],
        "liveQuery": { "id":"native-live", "document":"fragment Item on GraphqlSoupProject { id favorite: isFavorited }", "fragmentName":"Item", "since":since },
    })).unwrap()
    };
    let first = evaluate(&handle, live_request(None));
    assert_eq!(first["kind"], "live-query");
    assert_eq!(first["upserts"].as_array().unwrap().len(), 1);
    write_data(
        &handle,
        include_str!("project.graphql"),
        project_data(true),
        Some(VIEWER),
    );
    let registration = serde_json::from_value(first["registrationId"].clone()).unwrap();
    let next = serde_json::to_value(
        block_on(handle.resume_entity_filter(
            "native-live".into(),
            registration,
            first["revision"].as_str().map(str::to_owned),
        ))
        .unwrap()
        .unwrap(),
    )
    .unwrap();
    assert_eq!(next["reset"], false);
    assert!(next.get("keys").is_none());
    assert!(next["upserts"].as_array().unwrap().is_empty());
    assert_eq!(next["patches"].as_array().unwrap().len(), 1);
    assert_eq!(
        next["patches"][0]["fields"],
        json!([{ "path":["favorite"], "value":true }])
    );
    assert!(
        block_on(handle.resume_entity_filter(
            "native-live".into(),
            registration,
            Some("invalid".into()),
        ))
        .is_err()
    );
    let mut release = live_request(None);
    release.live_query.as_mut().unwrap().release = true;
    evaluate(&handle, release);
    assert!(
        block_on(handle.resume_entity_filter("native-live".into(), registration, None,))
            .unwrap()
            .is_none()
    );
}

#[test]
fn a_native_write_reports_the_live_views_it_left_unchanged() {
    let handle = spawn_handle();
    let project = |n: u16, favorite: bool| {
        json!({"user": {"id": VIEWER, "soup": {
            "items": [{"__typename": "GraphqlSoupProject", "id": id(n), "cacheProjection": null,
                "ownerId": VIEWER, "parentId": null, "createdAt": TIMESTAMP, "updatedAt": TIMESTAMP,
                "notifications": [], "properties": [], "isFavorited": favorite}],
        }}})
    };
    let query = include_str!("project.graphql");
    write_data(&handle, query, project(100, false), Some(VIEWER));
    write_data(&handle, query, project(101, false), Some(VIEWER));
    let mut filters = filters();
    filters["emailFilter"] = json!({"tree": {"literal": {"threadId": id(0)}}});
    filters["projectFilter"] = json!({"literal": {"projectIdSelf": id(100)}});
    let view = evaluate(
        &handle,
        serde_json::from_value(json!({
            "filters": filters, "sortMethod": "UPDATED_AT", "sortDirection": "DESC", "limit": 20,
            "baseline": [{"key": format!("GraphqlSoupProject:{}", id(100)), "sortTimestamp": TIMESTAMP}],
            "liveQuery": { "id": "native-live", "document": "fragment Item on GraphqlSoupProject { id favorite: isFavorited }", "fragmentName": "Item" },
        }))
        .unwrap(),
    );
    let observation = view["observationId"].as_str().unwrap().to_owned();

    // Another project changed: the view is proven as it was.
    let other = write_data(&handle, query, project(101, true), Some(VIEWER));
    assert!(other.revision_advanced);
    assert_eq!(other.unchanged_views, Some(vec![observation.clone()]));
    // Its own project changed: the view is left to read again.
    let own = write_data(&handle, query, project(100, true), Some(VIEWER));
    assert!(own.revision_advanced);
    assert_eq!(own.unchanged_views, Some(Vec::new()));
    // Nothing changed: no push, and no proof to send with it.
    let same = write_data(&handle, query, project(100, true), Some(VIEWER));
    assert!(!same.revision_advanced);
    assert_eq!(same.unchanged_views, None);
}

#[test]
fn native_live_query_resume_finishes_interrupted_retirement() {
    let handle = spawn_handle();
    hydrate(&handle);
    let project_key = format!("GraphqlSoupProject:{}", id(100));
    write_data(
        &handle,
        include_str!("project.graphql"),
        json!({"user": {"id": VIEWER, "soup": {
            "items": [{"__typename": "GraphqlSoupProject", "id": id(100), "cacheProjection": null,
                "ownerId": VIEWER, "parentId": null, "createdAt": TIMESTAMP, "updatedAt": TIMESTAMP,
                "notifications": [], "properties": [], "isFavorited": false}],
        }}}),
        Some(VIEWER),
    );
    let mut filters = filters();
    filters["emailFilter"] = json!({"tree": {"literal": {"threadId": id(0)}}});
    filters["projectFilter"] = json!({"literal": {"projectIdSelf": id(100)}});
    let live: EntityFilterRequest = serde_json::from_value(json!({
        "filters": filters, "sortMethod": "UPDATED_AT", "sortDirection": "DESC", "limit": 20,
        "baseline": [{"key": project_key, "sortTimestamp": TIMESTAMP}],
        "liveQuery": {"id": "interrupted-mail", "document": "fragment Item on GraphqlSoupProject { id }", "fragmentName": "Item"},
    })).unwrap();
    let first = evaluate(&handle, live);
    assert_eq!(first["kind"], "live-query", "{first}");
    assert_eq!(first["upserts"].as_array().unwrap().len(), 1);
    let registration = serde_json::from_value(first["registrationId"].clone()).unwrap();
    block_on(leave_closed_marker(&handle, "team:denied"));
    // Do not read authority first: this retained-view entry point must recover
    // the durable marker itself before returning any old content.
    assert!(
        block_on(handle.resume_entity_filter("interrupted-mail".into(), registration, None))
            .unwrap()
            .is_none()
    );
    block_on(async {
        let state = handle.inner.lock().await;
        assert_eq!(state.engine.unfinished_retirement().await.unwrap(), None);
    });
    let current = block_on(handle.current_authority("profile")).unwrap();
    assert!(current.ready);
    assert_eq!(current.policy.as_deref(), Some("team:denied"));
    block_on(async {
        use cache_core::store::Storage;
        // The cleanup empties the cache, as an account change does.
        assert!(
            handle
                .inner
                .lock()
                .await
                .engine
                .storage()
                .get_batch(&[EntityKey(project_key.into())])
                .await
                .unwrap()[0]
                .is_none()
        );
        assert!(
            handle
                .inner
                .lock()
                .await
                .engine
                .storage()
                .get_batch(&[EntityKey(key(4).into())])
                .await
                .unwrap()[0]
                .is_none()
        );
    });
}

#[test]
fn native_backfill_evaluates_unseen_mail_filters_without_query_baselines() {
    let handle = spawn_handle();
    assert_eq!(
        evaluate(&handle, request("ALL", None, 100, None))["kind"],
        "incomplete"
    );
    hydrate(&handle);
    for (view, importance, expected) in [
        ("INBOX", Some(true), vec![12, 6]),
        ("INBOX", Some(false), vec![10, 8, 4]),
        ("ALL", None, vec![12, 10, 9, 8, 6, 4]),
        ("DRAFTS", None, vec![12, 9, 6]),
        ("SENT", None, vec![12, 8, 4]),
    ] {
        let page = evaluate(&handle, request(view, importance, 100, None));
        assert_eq!(
            keys(&page),
            expected.into_iter().map(key).collect::<Vec<_>>()
        );
        assert_eq!(
            page["sortTimestamps"].as_array().unwrap().len(),
            keys(&page).len()
        );
        assert_eq!(page["optimistic"], false);
    }
    let mut unread = request("ALL", None, 100, None);
    unread.filters["emailFilter"] = json!({"tree": {"literal": {"read": false}}});
    assert_eq!(
        keys(&evaluate(&handle, unread)),
        vec![key(10), key(9), key(6)]
    );
}

#[test]
fn native_mail_pagination_and_cursors_that_survive_writes() {
    let handle = spawn_handle();
    write_data(&handle, MAIL, seed(), Some(VIEWER));
    let first = evaluate(&handle, request("ALL", None, 2, None));
    let first_cursor = first["nextCursor"].as_str().unwrap();
    let second = evaluate(&handle, request("ALL", None, 2, Some(first_cursor)));
    let third = evaluate(
        &handle,
        request("ALL", None, 2, second["nextCursor"].as_str()),
    );
    assert_eq!(
        [keys(&first), keys(&second), keys(&third)].concat(),
        vec![12, 10, 9, 8, 6, 4]
            .into_iter()
            .map(key)
            .collect::<Vec<_>>()
    );
    assert!(third["nextCursor"].is_null());
    assert_eq!(
        evaluate(&handle, request("INBOX", None, 2, Some(first_cursor)))["kind"],
        "stale-cursor"
    );
    write_data(&handle, PARTIAL, patch(VIEWER, 4, false), None);
    assert_eq!(
        keys(&evaluate(
            &handle,
            request("ALL", None, 2, Some(first_cursor))
        )),
        vec![key(9), key(8)]
    );
    assert!(block_on(handle.entity_filter(request("ALL", None, 2, Some("not a cursor")))).is_err());
}

#[test]
fn native_mail_projections_persist_and_reopen_with_a_new_cursor_generation() {
    let dir = tempfile::tempdir().unwrap();
    let database = TursoFileDatabase::new(dir.path().join("cache.turso")).unwrap();
    let handle = EngineHandle::new(database.open_or_reset("native-mail").unwrap(), None);
    hydrate(&handle);
    let page = evaluate(&handle, request("ALL", None, 2, None));
    let generation = handle.mail_generation.clone();
    handle.shutdown().unwrap();
    let reopened = EngineHandle::new(database.open_or_reset("native-mail").unwrap(), None);
    assert_ne!(generation, reopened.mail_generation);
    assert_eq!(
        keys(&evaluate(
            &reopened,
            request("INBOX", Some(false), 100, None)
        )),
        vec![key(10), key(8), key(4)]
    );
    assert_eq!(
        evaluate(
            &reopened,
            request("ALL", None, 2, page["nextCursor"].as_str())
        )["kind"],
        "stale-cursor"
    );
    reopened.shutdown().unwrap();
}

#[test]
fn native_invalidation_and_deletion_do_not_leave_stale_mail_candidates() {
    let handle = spawn_handle();
    hydrate(&handle);
    block_on(handle.invalidate(vec![key(4)])).unwrap();
    assert_eq!(
        keys(&evaluate(&handle, request("INBOX", Some(false), 100, None))),
        vec![key(10), key(8)]
    );
    hydrate(&handle);
    assert_eq!(
        keys(&evaluate(&handle, request("INBOX", Some(false), 100, None))),
        vec![key(10), key(8), key(4)]
    );
    block_on(handle.delete_records(vec![key(4)])).unwrap();
    assert_eq!(
        keys(&evaluate(&handle, request("INBOX", Some(false), 100, None))),
        vec![key(10), key(8)]
    );
    block_on(handle.clear()).unwrap();
    assert_eq!(
        evaluate(&handle, request("ALL", None, 100, None))["kind"],
        "incomplete"
    );
}

fn enqueue_archive(handle: &EngineHandle, n: u16) -> (String, String) {
    let result = block_on(handle.enqueue_optimistic_mutation(
        None,
        "00000000-0000-7000-8000-000000000001".into(),
        PARTIAL.into(),
        None,
        Variables::new(),
        patch(VIEWER, n, false),
        vec![],
        vec![],
        vec![],
        0,
        "native-runner".into(),
        10,
        1000,
        None,
        vec![],
        None,
    ))
    .unwrap();
    let InitialMutationClaimWire::Claimed { mutation } = result.initial_claim else {
        panic!("claim expected")
    };
    (result.transaction_id, mutation.lease_generation)
}

#[test]
fn native_trash_snapshot_requires_current_generation_and_a_new_queue_uuid() {
    let handle = spawn_handle();
    hydrate(&handle);
    let generation = block_on(handle.current_authority("profile"))
        .unwrap()
        .generation;
    let query = "mutation SetEmailThreadFolderStates($input: SetEmailThreadFolderStatesInput!) { setEmailThreadFolderStates(input: $input) { threadId error effect { __typename id } } }";
    let enqueue = |generation, uuid: &str| {
        block_on(handle.clone().with_generation(generation).enqueue_optimistic_mutation(
            None, uuid.into(), query.into(), Some("SetEmailThreadFolderStates".into()),
            json!({"input":{"field":"TRASHED","value":true,"threadIds":[id(4)]}}).as_object().unwrap().clone(),
            json!({"setEmailThreadFolderStates":[{"threadId":id(4),"error":null,"effect":{"__typename":"GraphqlSoupEmailThread","id":id(4)}}]}),
            vec![], vec![], vec![], 0, "native-runner".into(), 10, 1000, None, vec![], None,
        )).unwrap()
    };
    // Omitted generations are accepted for older bundles, but cannot supply
    // an authority-qualified preimage to a newer caller.
    assert!(enqueue(None, &id(901)).email_trash_restore.is_none());
    assert!(
        enqueue(Some(uuid::Uuid::from_u128(902)), &id(902))
            .email_trash_restore
            .is_none()
    );
    let first = enqueue(Some(generation), &id(903));
    let snapshot = first.email_trash_restore.unwrap();
    assert_eq!(snapshot.generation, generation);
    assert_eq!(snapshot.records.len(), 1);
    assert_eq!(snapshot.records[0].record["inboxVisible"], true);
    assert_eq!(snapshot.records[0].record_key.to_string(), key(4));
    let duplicate = enqueue(Some(generation), &id(903));
    assert!(matches!(
        duplicate.upsert_kind,
        MutationUpsertKindWire::ReplacedPending { .. }
    ));
    assert!(duplicate.email_trash_restore.is_none());
}

#[test]
fn native_trash_snapshot_precedes_the_membership_overlay() {
    let handle = spawn_handle();
    hydrate(&handle);
    let generation = block_on(handle.current_authority("profile"))
        .unwrap()
        .generation;
    let query = "mutation SetEmailThreadFolderStates($input: SetEmailThreadFolderStatesInput!) { setEmailThreadFolderStates(input: $input) { threadId error effect { __typename id inboxVisible mailAllPreview { id } mailDraftPreview { id } mailSentPreview { id } } } }";
    let result = block_on(handle.clone().with_generation(Some(generation)).enqueue_optimistic_mutation(
        None, id(904), query.into(), Some("SetEmailThreadFolderStates".into()),
        json!({"input":{"field":"TRASHED","value":true,"threadIds":[id(4)]}}).as_object().unwrap().clone(),
        json!({"setEmailThreadFolderStates":[{"threadId":id(4),"error":null,"effect":{"__typename":"GraphqlSoupEmailThread","id":id(4),"inboxVisible":false,"mailAllPreview":null,"mailDraftPreview":null,"mailSentPreview":null}}]}),
        vec![], vec![], vec![], 0, "native-runner".into(), 10, 1000, None, vec![], None,
    )).unwrap();
    let snapshot = result.email_trash_restore.unwrap();
    assert_eq!(snapshot.records[0].record["inboxVisible"], true);
    assert_eq!(snapshot.records[0].record["mailAllPreview"]["id"], id(1004));
    let selection = "fragment AfterTrash on GraphqlSoupEmailThread { id inboxVisible mailAllPreview { id } mailDraftPreview { id } mailSentPreview { id } }";
    let after =
        block_on(handle.read_records_by_keys(selection.into(), "AfterTrash".into(), vec![key(4)]))
            .unwrap();
    assert_eq!(after.records.len(), 1);
    assert_eq!(after.records[0].record["inboxVisible"], false);
    for field in ["mailAllPreview", "mailDraftPreview", "mailSentPreview"] {
        assert!(after.records[0].record[field].is_null());
    }
}

#[test]
fn native_optimistic_archive_rollback_and_commit_update_filter_membership() {
    let handle = spawn_handle();
    hydrate(&handle);
    let (transaction, generation) = enqueue_archive(&handle, 4);
    let optimistic = evaluate(&handle, request("INBOX", Some(false), 100, None));
    assert_eq!(keys(&optimistic), vec![key(10), key(8)]);
    assert_eq!(optimistic["optimistic"], true);
    block_on(handle.rollback_optimistic_write(transaction, "native-runner".into(), generation))
        .unwrap();
    assert_eq!(
        keys(&evaluate(&handle, request("INBOX", Some(false), 100, None))),
        vec![key(10), key(8), key(4)]
    );
    let (transaction, generation) = enqueue_archive(&handle, 4);
    block_on(handle.commit_optimistic_write(
        transaction,
        "native-runner".into(),
        generation,
        PARTIAL.into(),
        None,
        Variables::new(),
        patch(VIEWER, 4, false),
    ))
    .unwrap();
    let committed = evaluate(&handle, request("INBOX", Some(false), 100, None));
    assert_eq!(keys(&committed), vec![key(10), key(8)]);
    assert_eq!(committed["optimistic"], false);
}

#[test]
fn native_optimistic_mail_membership_survives_engine_restart() {
    let dir = tempfile::tempdir().unwrap();
    let database = TursoFileDatabase::new(dir.path().join("cache.turso")).unwrap();
    let handle = EngineHandle::new(database.open_or_reset("queued-mail").unwrap(), None);
    hydrate(&handle);
    let (transaction, generation) = enqueue_archive(&handle, 4);
    handle.shutdown().unwrap();
    let reopened = EngineHandle::new(database.open_or_reset("queued-mail").unwrap(), None);
    let page = evaluate(&reopened, request("INBOX", Some(false), 100, None));
    assert_eq!(keys(&page), vec![key(10), key(8)]);
    assert_eq!(page["optimistic"], true);
    block_on(reopened.rollback_optimistic_write(transaction, "native-runner".into(), generation))
        .unwrap();
    assert_eq!(
        keys(&evaluate(
            &reopened,
            request("INBOX", Some(false), 100, None)
        )),
        vec![key(10), key(8), key(4)]
    );
    reopened.shutdown().unwrap();
}

#[test]
fn native_identity_switch_does_not_borrow_old_mail_projection_inputs() {
    for hydration in [false, true] {
        let handle = spawn_handle();
        hydrate(&handle);
        let data = patch("macro|new@example.com", 4, true);
        let reset = if hydration {
            block_on(handle.hydrate_query(
                PARTIAL.into(),
                None,
                Variables::new(),
                data,
                Some("macro|new@example.com".into()),
                None,
            ))
            .unwrap()
            .write_result
            .reset
        } else {
            write_data(&handle, PARTIAL, data, Some("macro|new@example.com")).reset
        };
        assert!(reset);
        assert!(
            keys(&evaluate(&handle, request("ALL", None, 100, None))).is_empty(),
            "partial new-viewer data cannot borrow old-viewer proof"
        );
    }
}

#[test]
fn native_general_soup_filter_and_server_baseline_reconciliation() {
    let handle = spawn_handle();
    let project_key = format!("GraphqlSoupProject:{}", id(100));
    write_data(
        &handle,
        include_str!("project.graphql"),
        json!({"user": {"id": VIEWER, "soup": {
            "items": [{"__typename": "GraphqlSoupProject", "id": id(100), "cacheProjection": null,
                "ownerId": VIEWER, "parentId": null, "createdAt": TIMESTAMP, "updatedAt": TIMESTAMP,
                "notifications": [], "properties": [], "isFavorited": false}],
        }}}),
        Some(VIEWER),
    );
    let general_request = || {
        let mut request = request("ALL", None, 100, None);
        request.mail = None;
        request.filters["emailFilter"] = json!({"tree": {"literal": {"threadId": id(0)}}});
        request.filters["projectFilter"] = json!({"literal": {"projectIdSelf": id(100)}});
        request
    };
    let complete = evaluate(&handle, general_request());
    assert_eq!(complete["kind"], "complete");
    assert_eq!(complete["keys"], json!([project_key]));
    block_on(handle.invalidate(vec![project_key.clone()])).unwrap();
    let mut reconciled = general_request();
    reconciled.baseline = Some(vec![PredicateBaselineEntry {
        key: project_key.clone(),
        sort_timestamp: TIMESTAMP.into(),
        sort_primary: None,
    }]);
    let page = evaluate(&handle, reconciled);
    assert_eq!(page["kind"], "reconciled");
    assert_eq!(page["keys"], json!([project_key]));
    assert_eq!(page["retainedKeys"], json!([project_key]));
    let mut too_many = general_request();
    too_many.baseline = Some(
        (0..5001)
            .map(|_| PredicateBaselineEntry {
                key: project_key.clone(),
                sort_timestamp: TIMESTAMP.into(),
                sort_primary: None,
            })
            .collect(),
    );
    let error = block_on(handle.entity_filter(too_many)).err().unwrap();
    assert_eq!(error, "reconciliation baseline is too large");
    let mut unsupported = general_request();
    unsupported.sort_method = "VIEWED_UPDATED".into();
    assert_eq!(evaluate(&handle, unsupported)["kind"], "unsupported");
    // A property sort compiles through the same filter; its baseline carries
    // the row's key and update time.
    let mut sorted = general_request();
    sorted.sort_method = "PROPERTY".into();
    sorted.property_sort = Some(
        serde_json::from_value(json!({
            "kind": "date",
            "definitionId": "00000000-0000-4000-8000-000000000001",
            "offsetMinutes": 0,
        }))
        .unwrap(),
    );
    sorted.baseline = Some(vec![PredicateBaselineEntry {
        key: project_key.clone(),
        sort_timestamp: TIMESTAMP.into(),
        sort_primary: None,
    }]);
    let page = evaluate(&handle, sorted);
    assert_eq!(page["kind"], "reconciled");
    assert_eq!(page["keys"], json!([project_key]));
    let mut mismatched = general_request();
    mismatched.property_sort = Some(
        serde_json::from_value(json!({
            "kind": "date",
            "definitionId": "00000000-0000-4000-8000-000000000001",
            "offsetMinutes": 0,
        }))
        .unwrap(),
    );
    let error = block_on(handle.entity_filter(mismatched)).err().unwrap();
    assert_eq!(error, "a property sort needs the PROPERTY sort method");
}

#[test]
fn native_mail_confinement_never_admits_nonempty_deferred_partitions() {
    let handle = spawn_handle();
    hydrate(&handle);
    for (partition, id_field) in [
        ("crmContactFilter", "id"),
        ("agentSessionFilter", "id"),
        ("channelThreadFilter", "channelId"),
    ] {
        for tree in [
            json!({"literal": {id_field: id(999)}}),
            json!({"not": {"literal": {id_field: id(0)}}}),
            json!({"or": {"left": {"literal": {id_field: id(0)}}, "right": {"literal": {id_field: id(999)}}}}),
        ] {
            let mut query = request("ALL", None, 100, None);
            query.filters[partition] = tree;
            assert_eq!(
                evaluate(&handle, query)["kind"],
                "unsupported",
                "{partition}"
            );
        }
    }
}

/// An older cache opens without its Mail attachment facts: its attachment
/// lists read the server, other lists stay local, and the idle task writes
/// the facts after the first command, after which the lists answer locally.
#[test]
fn native_attachment_lists_read_the_server_until_the_idle_task_writes_the_facts() {
    let dir = tempfile::tempdir().unwrap();
    let database = TursoFileDatabase::new(dir.path().join("cache.turso")).unwrap();
    let handle = EngineHandle::new(database.open_or_reset("native-mail").unwrap(), None);
    hydrate(&handle);
    handle.shutdown().unwrap();
    let mut storage = database.open_or_reset("native-mail").unwrap();
    cache_turso::migration_test_hooks::forget_attachment_facts(&mut storage).unwrap();
    storage.try_close().unwrap();

    let reopened = EngineHandle::new(database.open_or_reset("native-mail").unwrap(), None);
    let attachments = || {
        let mut request = request("ALL", None, 100, None);
        request.filters["emailFilter"] = json!({"tree": {"literal": {"attachment": "PDF"}}});
        request
    };
    // Idle work starts only after a command, so this one finds them pending.
    assert_eq!(evaluate(&reopened, attachments())["kind"], "unsupported");
    assert_eq!(
        evaluate(&reopened, request("ALL", None, 100, None))["kind"],
        "mail-page"
    );
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !reopened.inner.idle_settled() {
        assert!(std::time::Instant::now() < deadline, "idle task never ran");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(
        !block_on(reopened.inner.lock())
            .engine
            .storage()
            .attachment_facts_pending()
    );
    assert_eq!(
        keys(&evaluate(&reopened, attachments())),
        Vec::<String>::new()
    );
    reopened.shutdown().unwrap();
}

#[test]
fn native_filter_rejects_malformed_requests_and_preserves_unsupported() {
    let handle = spawn_handle();
    hydrate(&handle);
    assert!(block_on(handle.entity_filter(request("ALL", None, 0, None))).is_err());
    let mut unsupported = request("ALL", None, 100, None);
    unsupported.sort_method = "VIEWED_UPDATED".into();
    assert_eq!(evaluate(&handle, unsupported)["kind"], "unsupported");
    assert!(
        serde_json::from_value::<EntityFilterRequest>(json!({
            "filters": {}, "sortMethod": "UPDATED_AT", "sortDirection": "DESC", "limit": -1,
        }))
        .is_err()
    );
}
