use super::*;

const MAIL_QUERY: &str = r#"query MailProjection {
    user { id soup(input: {initial: {}}) { items {
        __typename id ... on GraphqlSoupEmailThread { isRead }
    } } }
}"#;
const MAIL_MUTATION: &str = r#"mutation MailSeen($input: MarkEmailThreadSeenInput!) {
    markEmailThreadSeen(input: $input) { __typename id isRead }
}"#;
const THREAD_ID: &str = "00000000-0000-0000-0000-000000000001";
/// Never stored, so a write naming it must read storage.
const COLD_THREAD_ID: &str = "00000000-0000-0000-0000-000000000002";

#[wasm_bindgen_test(async)]
async fn trash_snapshot_is_generation_bound_and_not_replaced_on_uuid_retry() {
    const SCOPE: &str = "cache-wasm-email-trash-snapshot";
    let engine = fresh_engine(SCOPE).await;
    let seed = format!(
        "query RestoreSeed {{ user {{ id soup(input: {{initial:{{limit:20}}}}) {{ items {{ ...EmailTrashRestoreFields }} }} }} }} {}",
        include_str!("../../../../soup_filter_cache_adapter/src/mail/trash_restore.graphql")
    );
    resolved(engine.write_query(
        write_context(None), seed, None, js(serde_json::json!({})),
        js(serde_json::json!({"user":{"id":"mail-viewer","soup":{"items":[{
            "__typename":"GraphqlSoupEmailThread","id":THREAD_ID,"cacheProjection":null,
            "inboxVisible":true,"isSignal":false,"latestInboundMessageTs":"2025-01-02T00:00:00Z",
            "latestNonSpamMessageTs":"2025-01-03T00:00:00Z","latestOutboundMessageTs":null,
            "mailAllPreview":{"id":"00000000-0000-0000-0000-000000001001"},"mailDraftPreview":null,"mailSentPreview":null
        }]}}})), Some("mail-viewer".into()),
    )).await;
    let generation = test_generation(&engine).await;
    let queue = |uuid: &str, generation| {
        engine.enqueue_optimistic_mutation(
        None, uuid.into(),
        "mutation SetEmailThreadFolderStates($input: SetEmailThreadFolderStatesInput!) { setEmailThreadFolderStates(input: $input) { threadId error effect { __typename id } } }".into(),
        Some("SetEmailThreadFolderStates".into()),
        js(serde_json::json!({"input":{"field":"TRASHED","value":true,"threadIds":[THREAD_ID]}})),
        js(serde_json::json!({"setEmailThreadFolderStates":[{"threadId":THREAD_ID,"error":null,"effect":{"__typename":"GraphqlSoupEmailThread","id":THREAD_ID}}]})),
        JsValue::UNDEFINED, JsValue::UNDEFINED, JsValue::UNDEFINED,
        1.0, "mail-owner".into(), 1.0, 100.0, JsValue::UNDEFINED, JsValue::UNDEFINED,
        generation, JsValue::UNDEFINED,
    )
    };
    let first: serde_json::Value = from_js(
        resolved(queue(
            "00000000-0000-7000-8000-000000009001",
            generation.clone(),
        ))
        .await,
    );
    assert_eq!(
        first["emailTrashRestore"]["generation"].as_str(),
        generation.as_deref()
    );
    assert_eq!(
        first["emailTrashRestore"]["records"][0]["record"]["inboxVisible"],
        true
    );
    let duplicate: serde_json::Value =
        from_js(resolved(queue("00000000-0000-7000-8000-000000009001", generation)).await);
    assert_eq!(duplicate["upsertKind"]["kind"], "appended-after-active");
    assert!(duplicate.get("emailTrashRestore").is_none());
    let stale: serde_json::Value = from_js(
        resolved(queue(
            "00000000-0000-7000-8000-000000009002",
            Some("00000000-0000-7000-8000-000000009999".into()),
        ))
        .await,
    );
    assert!(stale.get("emailTrashRestore").is_none());
    // Unlike the no-op collision probes above, this installs the real Trash
    // membership. Capturing after enqueue would return no usable snapshot.
    let trashed: serde_json::Value = from_js(resolved(engine.enqueue_optimistic_mutation(
        None, "00000000-0000-7000-8000-000000009004".into(),
        "mutation SetEmailThreadFolderStates($input: SetEmailThreadFolderStatesInput!) { setEmailThreadFolderStates(input: $input) { threadId error effect { __typename id inboxVisible mailAllPreview { id } mailDraftPreview { id } mailSentPreview { id } } } }".into(),
        Some("SetEmailThreadFolderStates".into()),
        js(serde_json::json!({"input":{"field":"TRASHED","value":true,"threadIds":[THREAD_ID]}})),
        js(serde_json::json!({"setEmailThreadFolderStates":[{"threadId":THREAD_ID,"error":null,"effect":{"__typename":"GraphqlSoupEmailThread","id":THREAD_ID,"inboxVisible":false,"mailAllPreview":null,"mailDraftPreview":null,"mailSentPreview":null}}]})),
        JsValue::UNDEFINED, JsValue::UNDEFINED, JsValue::UNDEFINED,
        1.0, "mail-owner".into(), 1.0, 100.0, JsValue::UNDEFINED, JsValue::UNDEFINED,
        test_generation(&engine).await, JsValue::UNDEFINED,
    )).await);
    assert_eq!(
        trashed["emailTrashRestore"]["records"][0]["record"]["inboxVisible"],
        true
    );
    assert_eq!(
        trashed["emailTrashRestore"]["records"][0]["record"]["mailAllPreview"]["id"],
        "00000000-0000-0000-0000-000000001001"
    );
    let after: serde_json::Value = from_js(resolved(engine.read_records_by_keys(
        "fragment AfterTrash on GraphqlSoupEmailThread { id inboxVisible mailAllPreview { id } mailDraftPreview { id } mailSentPreview { id } }".into(),
        "AfterTrash".into(), js(serde_json::json!([format!("GraphqlSoupEmailThread:{THREAD_ID}")])),
    )).await);
    assert_eq!(after["records"].as_array().unwrap().len(), 1);
    assert_eq!(after["records"][0]["record"]["inboxVisible"], false);
    for field in ["mailAllPreview", "mailDraftPreview", "mailSentPreview"] {
        assert!(after["records"][0]["record"][field].is_null());
    }
    close_and_destroy(&engine, SCOPE).await;
}

#[wasm_bindgen_test(async)]
async fn trash_snapshot_storage_failure_preserves_the_reset_latch() {
    const SCOPE: &str = "cache-wasm-email-trash-snapshot-reset";
    let engine = fresh_engine(SCOPE).await;
    let generation = test_generation(&engine).await;
    engine.arm_storage_fault(TestStorageFault::GetBatch).await;
    assert_reset_required(engine.enqueue_optimistic_mutation(
        None, "00000000-0000-7000-8000-000000009003".into(),
        "mutation SetEmailThreadFolderStates($input: SetEmailThreadFolderStatesInput!) { setEmailThreadFolderStates(input: $input) { threadId error effect { __typename id } } }".into(),
        Some("SetEmailThreadFolderStates".into()),
        js(serde_json::json!({"input":{"field":"TRASHED","value":true,"threadIds":[COLD_THREAD_ID]}})),
        js(serde_json::json!({"setEmailThreadFolderStates":[]})),
        JsValue::UNDEFINED, JsValue::UNDEFINED, JsValue::UNDEFINED,
        1.0, "mail-owner".into(), 1.0, 100.0, JsValue::UNDEFINED, JsValue::UNDEFINED,
        generation, JsValue::UNDEFINED,
    )).await;
    assert_reset_required(engine.bound_identity()).await;
    resolved(engine.physical_reset()).await;
    close_and_destroy(&engine, SCOPE).await;
}

fn mutation_data(thread_id: &str) -> serde_json::Value {
    serde_json::json!({"markEmailThreadSeen": {
        "__typename": "GraphqlSoupEmailThread", "id": thread_id, "isRead": true
    }})
}

fn enqueue(engine: &CacheEngine, generation: Option<String>) -> js_sys::Promise {
    engine.enqueue_optimistic_mutation(
        None,
        "00000000-0000-4000-8000-000000000007".into(),
        MAIL_MUTATION.into(),
        None,
        js(serde_json::json!({"input":{"threadId":THREAD_ID}})),
        js(mutation_data(THREAD_ID)),
        JsValue::UNDEFINED,
        JsValue::UNDEFINED,
        JsValue::UNDEFINED,
        1.0,
        "mail-owner".into(),
        1.0,
        100.0,
        JsValue::UNDEFINED,
        JsValue::UNDEFINED,
        generation,
        JsValue::UNDEFINED,
    )
}

enum WritePath {
    Query,
    Hydration,
    Enqueue,
    Commit,
}

#[wasm_bindgen_test(async)]
async fn mail_projection_reads_latch_reset_required_for_all_write_paths() {
    const SCOPE: &str = "cache-wasm-mail-projection-reset-latch";
    let engine = fresh_engine(SCOPE).await;
    for path in [
        WritePath::Query,
        WritePath::Hydration,
        WritePath::Enqueue,
        WritePath::Commit,
    ] {
        let data = serde_json::json!({"user":{"id":"mail-viewer","soup":{"items":[{
            "__typename":"GraphqlSoupEmailThread", "id":THREAD_ID, "isRead":false
        }]}}});
        // Warm the identity cache before arming GetBatch so the error comes
        // from Mail projection extraction, not identity loading.
        resolved(engine.write_query(
            write_context(None),
            MAIL_QUERY.into(),
            None,
            js(serde_json::json!({})),
            js(data.clone()),
            Some("mail-viewer".into()),
        ))
        .await;
        let generation = test_generation(&engine).await;
        let claim: Option<serde_json::Value> = if matches!(path, WritePath::Commit) {
            Some(from_js(
                resolved(enqueue(&engine, generation.clone())).await,
            ))
        } else {
            None
        };
        // The warm-up left THREAD_ID hot, so the write also names a cold thread
        // that the Mail projection must read from storage.
        let data = serde_json::json!({"user":{"id":"mail-viewer","soup":{"items":[
            {"__typename":"GraphqlSoupEmailThread", "id":THREAD_ID, "isRead":false},
            {"__typename":"GraphqlSoupEmailThread", "id":COLD_THREAD_ID, "isRead":false}
        ]}}});
        engine.arm_storage_fault(TestStorageFault::GetBatch).await;
        let promise = match path {
            WritePath::Query => engine.write_query(
                write_context(None),
                MAIL_QUERY.into(),
                None,
                js(serde_json::json!({})),
                js(data.clone()),
                Some("mail-viewer".into()),
            ),
            WritePath::Hydration => engine.hydrate_query(
                MAIL_QUERY.into(),
                None,
                js(serde_json::json!({})),
                js(data.clone()),
                Some("mail-viewer".into()),
                JsValue::UNDEFINED,
                JsValue::UNDEFINED,
            ),
            WritePath::Enqueue => enqueue(&engine, generation.clone()),
            WritePath::Commit => {
                let claim = claim.unwrap();
                engine.commit_optimistic_write(
                    claim["transactionId"].as_str().unwrap().into(),
                    "mail-owner".into(),
                    claim["initialClaim"]["mutation"]["leaseGeneration"]
                        .as_str()
                        .unwrap()
                        .into(),
                    MAIL_MUTATION.into(),
                    None,
                    js(serde_json::json!({"input":{"threadId":THREAD_ID}})),
                    // The enqueue left THREAD_ID hot; a cold thread makes the
                    // Mail projection read storage.
                    js(mutation_data(COLD_THREAD_ID)),
                    generation,
                )
            }
        };
        assert_reset_required(promise).await;
        assert_reset_required(engine.bound_identity()).await;
        assert_reset_required(engine.clear()).await;
        resolved(engine.physical_reset()).await;
        let identity: Option<String> = from_js(resolved(engine.bound_identity()).await);
        assert_eq!(identity, None);
    }
    close_and_destroy(&engine, SCOPE).await;
}
