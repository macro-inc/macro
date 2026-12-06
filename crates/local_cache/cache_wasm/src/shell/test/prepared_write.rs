//! `prepareWrite`, `stepWrite`, `stageWrite` and `commitWrite`: a network
//! query write in slices that let reads run between them.

use super::*;

const READER: &str = "tab:reader";
const ORIGIN: &str = "tab:origin";

fn registered_context() -> JsValue {
    js(serde_json::json!({
        "originOpId": ORIGIN,
        "registration": { "opId": ORIGIN, "entityResolvers": [] }
    }))
}

fn write_new(engine: &CacheEngine, document_id: &str) -> js_sys::Promise {
    engine.write_query(
        registered_context(),
        QUERY.into(),
        Some("Soup".into()),
        js(variables()),
        js(soup_data(document_id)),
        Some("user-1".into()),
    )
}

fn prepare_new(engine: &CacheEngine, document_id: &str) -> js_sys::Promise {
    engine.prepare_write(
        registered_context(),
        QUERY.into(),
        Some("Soup".into()),
        js(variables()),
        js(soup_data(document_id)),
        Some("user-1".into()),
    )
}

fn read_soup(engine: &CacheEngine) -> js_sys::Promise {
    engine.read_query(
        Some(READER.into()),
        QUERY.into(),
        Some("Soup".into()),
        js(variables()),
        JsValue::UNDEFINED,
    )
}

/// A write's reply without the time its proof took.
fn reply(value: JsValue) -> serde_json::Value {
    let mut reply: serde_json::Value = from_js(value);
    if let Some(reply) = reply.as_object_mut() {
        reply.remove("proofMs");
    }
    reply
}

/// What the cache holds for the query, its revision, and which operations
/// the next write to the query reaches: the one the write registered among
/// them.
async fn written_state(engine: &CacheEngine) -> serde_json::Value {
    let soup: serde_json::Value = from_js(resolved(read_soup(engine)).await);
    let revision: String = from_js(resolved(engine.current_revision()).await);
    let next = reply(resolved(write_soup(engine, "doc-next")).await);
    serde_json::json!({ "soup": soup, "revision": revision, "next": next })
}

/// The cache before the write: on a bound account, the reader registered
/// on the query.
async fn seeded(scope: &str, bound: bool) -> CacheEngine {
    let engine = fresh_engine(scope).await;
    if bound {
        resolved(write_soup(&engine, "doc-bound")).await;
    }
    resolved(read_soup(&engine)).await;
    engine
}

fn wal_position(state: &CacheState) -> Option<WalPosition> {
    state.wal_position()
}

/// Reads between the slices see the cache as it was before the write, and
/// the commit replies and leaves the cache as `writeQuery` does, its
/// registration included. A write that would bind the account is not
/// staged and runs whole at commit.
#[wasm_bindgen_test(async)]
async fn a_prepared_write_lets_reads_run_then_commits_as_write_query_does() {
    const SCOPE: &str = "cache-wasm-prepared-write";
    for bound in [true, false] {
        let engine = seeded(SCOPE, bound).await;
        let whole = reply(resolved(write_new(&engine, "doc-new")).await);
        let whole_state = written_state(&engine).await;
        close_and_destroy(&engine, SCOPE).await;

        let engine = seeded(SCOPE, bound).await;
        engine.reset_write_counters().await;
        let before: serde_json::Value = from_js(resolved(read_soup(&engine)).await);
        resolved(prepare_new(&engine, "doc-new")).await;
        assert_eq!(
            from_js::<serde_json::Value>(resolved(read_soup(&engine)).await),
            before
        );
        while from_js::<bool>(resolved(engine.step_write()).await) {
            assert_eq!(
                from_js::<serde_json::Value>(resolved(read_soup(&engine)).await),
                before
            );
        }
        resolved(engine.stage_write()).await;
        assert_eq!(
            from_js::<serde_json::Value>(resolved(read_soup(&engine)).await),
            before
        );
        let split = reply(resolved(engine.commit_write()).await);
        assert_eq!(split, whole, "bound {bound}");
        let state = engine.state.lock().await;
        assert_eq!(
            (
                state.projection_reads,
                state.staged_commits,
                state.stages_kept
            ),
            (1, usize::from(bound), usize::from(bound)),
            "bound {bound}"
        );
        drop(state);
        assert_eq!(written_state(&engine).await, whole_state, "bound {bound}");

        let error = JsFuture::from(engine.commit_write())
            .await
            .expect_err("nothing left to commit");
        assert_eq!(
            js_sys::Reflect::get(&error, &"message".into())
                .unwrap()
                .as_string()
                .unwrap(),
            "no prepared write to commit"
        );
        close_and_destroy(&engine, SCOPE).await;
    }
}

/// A write that commits between the slices leaves the staged write unused:
/// the commit writes as a `writeQuery` issued after it would.
#[wasm_bindgen_test(async)]
async fn a_write_between_the_slices_makes_the_commit_write_whole() {
    const SCOPE: &str = "cache-wasm-prepared-write-moved";
    let engine = seeded(SCOPE, true).await;
    resolved(write_soup(&engine, "doc-between")).await;
    let whole = reply(resolved(write_new(&engine, "doc-new")).await);
    let whole_state = written_state(&engine).await;
    close_and_destroy(&engine, SCOPE).await;

    let engine = seeded(SCOPE, true).await;
    resolved(prepare_new(&engine, "doc-new")).await;
    resolved(engine.stage_write()).await;
    resolved(write_soup(&engine, "doc-between")).await;
    assert_eq!(reply(resolved(engine.commit_write()).await), whole);
    let state = engine.state.lock().await;
    assert_eq!((state.stages_kept, state.staged_commits), (1, 0));
    drop(state);
    assert_eq!(written_state(&engine).await, whole_state);
    close_and_destroy(&engine, SCOPE).await;
}

/// The slices before the commit write nothing: the WAL does not move and
/// leaves nothing to flush, and a cache closed between them, as a worker
/// that stops does, opens again as it was before the write.
#[wasm_bindgen_test(async)]
async fn the_slices_before_the_commit_write_nothing() {
    const SCOPE: &str = "cache-wasm-prepared-write-durable";
    let engine = seeded(SCOPE, true).await;
    resolved(engine.flush_wal()).await;
    let position = wal_position(&*engine.state.lock().await);
    let soup: serde_json::Value = from_js(resolved(read_soup(&engine)).await);

    resolved(prepare_new(&engine, "doc-new")).await;
    while from_js::<bool>(resolved(engine.step_write()).await) {}
    resolved(engine.stage_write()).await;
    assert_eq!(wal_position(&*engine.state.lock().await), position);
    assert!(
        !from_js::<bool>(resolved(engine.flush_wal()).await),
        "the slices left nothing to flush"
    );
    assert_eq!(engine.state.lock().await.stages_kept, 1);

    resolved(engine.close()).await;
    let engine = open_cache(SCOPE.into(), None).await.expect("open cache");
    assert_eq!(
        from_js::<serde_json::Value>(resolved(read_soup(&engine)).await),
        soup
    );
    let error = JsFuture::from(engine.commit_write())
        .await
        .expect_err("a reopened cache keeps no prepared write");
    assert_eq!(
        js_sys::Reflect::get(&error, &"message".into())
            .unwrap()
            .as_string()
            .unwrap(),
        "no prepared write to commit"
    );
    close_and_destroy(&engine, SCOPE).await;
}

/// A failure between the slices that latches a reset, as a failed WAL flush
/// does, fails the commit with the reset marker, and it writes nothing.
#[wasm_bindgen_test(async)]
async fn a_reset_latched_between_the_slices_fails_the_commit() {
    const SCOPE: &str = "cache-wasm-prepared-write-reset";
    let engine = seeded(SCOPE, true).await;
    resolved(prepare_new(&engine, "doc-new")).await;
    resolved(engine.stage_write()).await;
    engine.arm_storage_fault(TestStorageFault::GetBatch).await;
    resolved(engine.invalidate_keys(vec!["GraphqlSoupDocument:doc-bound".into()])).await;
    assert_reset_required(read_soup(&engine)).await;
    assert_reset_required(engine.commit_write()).await;
    let state = engine.state.lock().await;
    assert!(state.reset_required);
    assert!(state.prepared_write.is_none());
    assert_eq!(state.staged_commits, 0);
    drop(state);
    close_and_destroy(&engine, SCOPE).await;
}
