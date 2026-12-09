use super::HydrationResultWire;

#[test]
fn scoped_first_binding_preserves_the_generation_without_notifying_windows() {
    use cache_core::engine::authority::CacheAuthority;
    use std::sync::{Arc, Mutex};
    use tauri::{Listener, Manager};

    for publication in ["write", "hydrate", "scoped-hydrate", "people"] {
        let handle = crate::engine::EngineHandle::new(
            cache_turso::TursoStorage::open_in_memory("profile").unwrap(),
            None,
        );
        let before = pollster::block_on(handle.current_authority("profile")).unwrap();
        let inspect = handle.clone();
        let mut scope = cache_core::engine::HydrationScope {
            identity: "macro|viewer@example.com".into(),
            storage_generation: pollster::block_on(handle.current_storage_generation())
                .unwrap()
                .parse()
                .unwrap(),
            contact_fence: None,
        };
        if publication == "people" {
            scope.contact_fence = Some(
                pollster::block_on(handle.contact_snapshot(
                    cache_core::people::sync::ContactSnapshotRequest {
                        scope: scope.clone(),
                        scan: None,
                    },
                ))
                .unwrap()
                .fence,
            );
        }
        let app = tauri::test::mock_builder()
            .build(tauri::test::mock_context(tauri::test::noop_assets()))
            .unwrap();
        let emitter = app.handle().clone();
        let competing = handle.clone();
        let handle = handle.with_authority_listener("profile".into(), move |authority| {
            crate::emit_cache_event(&emitter, "graphql-cache://authority-changed", authority);
        });
        app.manage(crate::CacheState::with_cache(crate::InitializedCache {
            scope: "profile".into(),
            handle,
            webview_clients: Default::default(),
            any_untracked_client: false,
        }));
        let events = Arc::new(Mutex::new(Vec::<CacheAuthority>::new()));
        let received = events.clone();
        app.listen("graphql-cache://authority-changed", move |event| {
            // The event must be sent before another command can acquire the owner.
            let mut next = std::pin::pin!(competing.current_revision());
            let mut context = std::task::Context::from_waker(std::task::Waker::noop());
            assert!(std::future::Future::poll(next.as_mut(), &mut context).is_pending());
            received
                .lock()
                .unwrap()
                .push(serde_json::from_str(event.payload()).unwrap());
        });
        pollster::block_on(async {
            let query = "{ user { id } }".to_owned();
            let data = serde_json::json!({"user": {"id": "macro|viewer@example.com"}});
            let identity = Some("macro|viewer@example.com".into());
            match publication {
                "write" => {
                    super::graphql_cache_write(
                        app.handle().clone(),
                        app.state(),
                        Some(before.generation),
                        None,
                        None,
                        query,
                        None,
                        None,
                        data,
                        identity,
                        None,
                        None,
                    )
                    .await
                    .unwrap();
                }
                "hydrate" => {
                    super::graphql_cache_hydrate(
                        app.handle().clone(),
                        app.state(),
                        Some(before.generation),
                        query,
                        None,
                        None,
                        data,
                        identity,
                        None,
                    )
                    .await
                    .unwrap();
                }
                "scoped-hydrate" => {
                    super::graphql_cache_hydrate_scoped(
                        app.state(),
                        Some(before.generation),
                        super::ScopedHydrationRequest {
                            query,
                            operation_name: None,
                            variables: None,
                            data,
                            identity,
                            hydration_scope: scope,
                        },
                        None,
                    )
                    .await
                    .unwrap();
                }
                "people" => {
                    super::graphql_cache_people_update(
                        app.state(),
                        Some(before.generation),
                        cache_core::people::ContextUpdate {
                            scope,
                            epoch: uuid::Uuid::now_v7(),
                            action: cache_core::people::ContextAction::Begin {
                                previous_epoch: None,
                            },
                        },
                        None,
                    )
                    .await
                    .unwrap();
                }
                _ => unreachable!(),
            }
        });
        let events = events.lock().unwrap();
        assert!(events.is_empty());
        let after = pollster::block_on(inspect.current_authority("profile")).unwrap();
        assert_eq!(after.generation, before.generation);
        assert_eq!(after.account.as_deref(), Some("macro|viewer@example.com"));
    }
}

#[test]
fn hydration_results_preserve_the_native_advancement_bit() {
    for revision_advanced in [false, true] {
        for result in [
            HydrationResultWire::Data {
                unchanged_views: vec!["window".into()],
                search_changed_buckets: ["note".into()].into(),
                data: serde_json::json!({"cursor": null}),
                revision: "7".to_string(),
                revision_advanced,
            },
            HydrationResultWire::Void {
                unchanged_views: vec!["window".into()],
                search_changed_buckets: ["note".into()].into(),
                revision: "7".to_string(),
                revision_advanced,
            },
        ] {
            let json = serde_json::to_value(result).unwrap();
            assert_eq!(json["revisionAdvanced"], revision_advanced);
            assert_eq!(json["revision"], "7");
            assert_eq!(json["unchangedViews"], serde_json::json!(["window"]));
            assert_eq!(json["searchChangedBuckets"], serde_json::json!(["note"]));
            assert!(json.get("revision_advanced").is_none());
        }
    }
}

#[test]
fn cache_commands_preserve_flat_arguments_and_validate_write_generations() {
    let app = tauri::test::mock_builder()
        .manage(crate::CacheState::default())
        .invoke_handler(tauri::generate_handler![
            super::graphql_cache_read,
            super::graphql_cache_write,
            super::graphql_cache_rollback_optimistic_write,
        ])
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();

    for (command, body) in [
        (
            "graphql_cache_write",
            serde_json::json!({"query": "{ user { id } }", "data": {"user":{"id":"viewer"}}}),
        ),
        (
            "graphql_cache_read",
            serde_json::json!({"query": "{ user { id } }"}),
        ),
        (
            "graphql_cache_rollback_optimistic_write",
            serde_json::json!({
                "transactionId": "queued-write",
                "leaseOwner": "native-owner",
                "leaseGeneration": "1",
                "error": "Rejected",
            }),
        ),
    ] {
        for generation in [
            None,
            Some(serde_json::Value::Null),
            Some(serde_json::json!("00000000-0000-0000-0000-000000000001")),
            Some(serde_json::json!("invalid")),
        ] {
            let malformed = generation.as_ref().is_some_and(|value| value == "invalid");
            let mut body = body.clone();
            if let Some(generation) = generation {
                body["generation"] = generation;
            }
            let response = tauri::test::get_ipc_response(
                &webview,
                tauri::webview::InvokeRequest {
                    cmd: command.into(),
                    callback: tauri::ipc::CallbackFn(0),
                    error: tauri::ipc::CallbackFn(1),
                    url: if cfg!(any(windows, target_os = "android")) {
                        "http://tauri.localhost"
                    } else {
                        "tauri://localhost"
                    }
                    .parse()
                    .unwrap(),
                    body: tauri::ipc::InvokeBody::Json(body),
                    headers: Default::default(),
                    invoke_key: tauri::test::INVOKE_KEY.into(),
                },
            );
            let error = response.expect_err("the cache was not initialized");
            if malformed && command == "graphql_cache_write" {
                assert!(error.as_str().unwrap().starts_with(&format!(
                    "invalid args `generation` for command `{command}`:"
                )));
            } else {
                assert_eq!(
                    error,
                    "graphql cache not initialized (call graphql_cache_init first)"
                );
            }
        }
    }
}

#[test]
fn legacy_payloads_omit_generation_through_the_invoke_handler() {
    let handle = crate::engine::EngineHandle::new(
        cache_turso::TursoStorage::open_in_memory("legacy-profile").unwrap(),
        None,
    );
    let app = tauri::test::mock_builder()
        .manage(crate::CacheState::with_cache(crate::InitializedCache {
            scope: "legacy-profile".into(),
            handle,
            webview_clients: Default::default(),
            any_untracked_client: true,
        }))
        .invoke_handler(tauri::generate_handler![
            super::graphql_cache_write,
            super::graphql_cache_read,
            super::graphql_cache_watch
        ])
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    for (command, body) in [
        (
            "graphql_cache_write",
            serde_json::json!({"query":"{ user { id } }", "data":{"user":{"id":"viewer"}}, "identity":"viewer"}),
        ),
        (
            "graphql_cache_read",
            serde_json::json!({"query":"{ user { id } }"}),
        ),
        (
            "graphql_cache_watch",
            serde_json::json!({"query":"{ user { id } }", "opId":"legacy:watch"}),
        ),
    ] {
        assert!(body.get("generation").is_none());
        assert!(body.get("authority").is_none());
        let response = tauri::test::get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: command.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: if cfg!(any(windows, target_os = "android")) {
                    "http://tauri.localhost"
                } else {
                    "tauri://localhost"
                }
                .parse()
                .unwrap(),
                body: tauri::ipc::InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.into(),
            },
        )
        .expect("deployed argument omissions must reach the engine")
        .deserialize::<serde_json::Value>()
        .unwrap();
        if command != "graphql_cache_write" {
            assert_eq!(response["kind"], "hit");
            assert_eq!(
                response["data"],
                serde_json::json!({"user":{"id":"viewer"}})
            );
        }
    }
}
#[test]
fn teardown_webview_prunes_only_terminated_webview_clients_and_supports_single_webview_fallback() {
    use std::collections::{HashMap, HashSet};

    pollster::block_on(async {
        let handle = crate::engine::EngineHandle::new(
            cache_turso::TursoStorage::open_in_memory("teardown-profile").unwrap(),
            None,
        );
        let query = "{ user { id } }".to_owned();
        let initial = serde_json::json!({"user": {"id": "viewer-1"}});
        let updated = serde_json::json!({"user": {"id": "viewer-2"}});
        handle
            .write(crate::engine::WriteRequest {
                origin_op_id: None,
                registration: None,
                query: query.clone(),
                operation_name: None,
                variables: Default::default(),
                data: initial,
                identity: None,
            })
            .await
            .unwrap();
        for op_id in ["main-client:1", "main-client:2", "other-client:1"] {
            let _ = handle
                .read(
                    Some(op_id.to_owned()),
                    query.clone(),
                    None,
                    Default::default(),
                    Vec::new(),
                )
                .await
                .unwrap();
        }
        let mut webview_clients = HashMap::new();
        webview_clients.insert("main".to_owned(), HashSet::from(["main-client".to_owned()]));
        webview_clients.insert(
            "secondary".to_owned(),
            HashSet::from(["other-client".to_owned()]),
        );
        let state = crate::CacheState::with_cache(crate::InitializedCache {
            scope: "teardown-profile".into(),
            handle: handle.clone(),
            webview_clients,
            any_untracked_client: false,
        });

        // Snapshot dead clients synchronously BEFORE a replacement document
        // initializes on the same webview label, then finish teardown async.
        let teardown_main = state.teardown_webview("main", true);
        {
            let mut guard = state.cache.lock().unwrap();
            guard
                .initialized
                .as_mut()
                .unwrap()
                .webview_clients
                .entry("main".to_owned())
                .or_default()
                .insert("replacement-client".to_owned());
        }
        let _ = handle
            .read(
                Some("replacement-client:1".to_owned()),
                query.clone(),
                None,
                Default::default(),
                Vec::new(),
            )
            .await
            .unwrap();

        let removed = teardown_main.await;
        assert_eq!(removed, 2);
        let write = handle
            .write(crate::engine::WriteRequest {
                origin_op_id: None,
                registration: None,
                query: query.clone(),
                operation_name: None,
                variables: Default::default(),
                data: updated,
                identity: None,
            })
            .await
            .unwrap();
        let mut remaining = write.affected_ops;
        remaining.sort();
        assert_eq!(remaining, vec!["other-client:1", "replacement-client:1"]);

        // Duplicate termination with no untracked legacy clients is a safe no-op.
        assert_eq!(state.teardown_webview("unknown-label", true).await, 0);

        // Single-webview mobile fallback tears down only untracked legacy-bundle
        // ops assigned before termination, leaving a replacement document's new
        // subscriptions intact even when teardown runs after reload.
        state
            .cache
            .lock()
            .unwrap()
            .initialized
            .as_mut()
            .unwrap()
            .any_untracked_client = true;
        let teardown_fallback = state.teardown_webview("untracked-main", true);
        let _ = handle
            .read(
                Some("post-reload-client:1".to_owned()),
                query.clone(),
                None,
                Default::default(),
                Vec::new(),
            )
            .await
            .unwrap();
        let removed_fallback = teardown_fallback.await;
        assert_eq!(removed_fallback, 2);
        let write_after = handle
            .write(crate::engine::WriteRequest {
                origin_op_id: None,
                registration: None,
                query,
                operation_name: None,
                variables: Default::default(),
                data: serde_json::json!({"user": {"id": "viewer-3"}}),
                identity: None,
            })
            .await
            .unwrap();
        assert_eq!(write_after.affected_ops, vec!["post-reload-client:1"]);
    });
}

#[test]
fn teardown_client_before_init_completion_prevents_leaking_client_id_and_shrink_spawns_cleanly() {
    use tauri::Manager;

    // Start from an uninitialized CacheState (cold start) so teardown arriving
    // before `InitializedCache` is published is still remembered.
    let app = tauri::test::mock_builder()
        .manage(crate::CacheState::default())
        .invoke_handler(tauri::generate_handler![
            super::graphql_cache_init_with_schema,
            super::graphql_cache_teardown_client,
        ])
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let invoke = |command: &str, body: serde_json::Value| {
        tauri::test::get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: command.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: if cfg!(any(windows, target_os = "android")) {
                    "http://tauri.localhost"
                } else {
                    "tauri://localhost"
                }
                .parse()
                .unwrap(),
                body: tauri::ipc::InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.into(),
            },
        )
    };

    // Cold-start teardown arrives BEFORE `InitializedCache` exists.
    let removed_cold: usize = invoke(
        "graphql_cache_teardown_client",
        serde_json::json!({"clientId": "cold-start-timed-out"}),
    )
    .expect("cold-start teardown_client succeeds")
    .deserialize()
    .unwrap();
    assert_eq!(removed_cold, 0);

    // Publish an in-memory engine (as cold-start `open_cache` does), keeping
    // the cold-start retirement record in `CacheSlot`.
    let handle = crate::engine::EngineHandle::new(
        cache_turso::TursoStorage::open_in_memory("teardown-race-profile").unwrap(),
        None,
    );
    {
        let state = app.state::<crate::CacheState>();
        let mut guard = state.cache.lock().unwrap();
        guard.initialized = Some(crate::InitializedCache {
            scope: "teardown-race-profile".into(),
            handle: handle.clone(),
            webview_clients: Default::default(),
            any_untracked_client: false,
        });
    }

    // Warm-cache teardown arrives before an in-flight init finishes.
    let removed_warm: usize = invoke(
        "graphql_cache_teardown_client",
        serde_json::json!({"clientId": "timed-out-client"}),
    )
    .expect("teardown_client succeeds")
    .deserialize()
    .unwrap();
    assert_eq!(removed_warm, 0);

    // Late inits complete afterwards and must not re-insert either retired client id.
    for client_id in ["cold-start-timed-out", "timed-out-client"] {
        invoke(
            "graphql_cache_init_with_schema",
            serde_json::json!({
                "scope": "teardown-race-profile",
                "schemaSdl": cache_core::meta::BUNDLED_SCHEMA_SDL,
                "clientId": client_id,
            }),
        )
        .expect("init_with_schema succeeds");
    }

    {
        let state = app.state::<crate::CacheState>();
        let guard = state.cache.lock().unwrap();
        assert!(
            guard
                .initialized
                .as_ref()
                .unwrap()
                .webview_clients
                .is_empty()
        );
    }

    // Engine also retired the cold-start client when its late init settled, so
    // any late read from it cannot register an operation.
    pollster::block_on(async {
        let query = "{ user { id } }".to_owned();
        handle
            .write(crate::engine::WriteRequest {
                origin_op_id: None,
                registration: None,
                query: query.clone(),
                operation_name: None,
                variables: Default::default(),
                data: serde_json::json!({"user": {"id": "viewer-1"}}),
                identity: None,
            })
            .await
            .unwrap();
        let _ = handle
            .read(
                Some("cold-start-timed-out:1".to_owned()),
                query.clone(),
                None,
                Default::default(),
                Vec::new(),
            )
            .await
            .unwrap();
        let write = handle
            .write(crate::engine::WriteRequest {
                origin_op_id: None,
                registration: None,
                query,
                operation_name: None,
                variables: Default::default(),
                data: serde_json::json!({"user": {"id": "viewer-2"}}),
                identity: None,
            })
            .await
            .unwrap();
        assert!(write.affected_ops.is_empty());
    });

    // A fresh client id after teardown registers normally.
    invoke(
        "graphql_cache_init_with_schema",
        serde_json::json!({
            "scope": "teardown-race-profile",
            "schemaSdl": cache_core::meta::BUNDLED_SCHEMA_SDL,
            "clientId": "fresh-client",
        }),
    )
    .expect("fresh init_with_schema succeeds");

    {
        let state = app.state::<crate::CacheState>();
        let guard = state.cache.lock().unwrap();
        let main_clients = guard
            .initialized
            .as_ref()
            .unwrap()
            .webview_clients
            .get("main")
            .unwrap();
        assert!(main_clients.contains("fresh-client"));
        assert!(!main_clients.contains("timed-out-client"));
        assert!(!main_clients.contains("cold-start-timed-out"));
    }

    // Compile and run the exact off-UI-thread spawn pattern used by diagnostics::ios.
    let app_for_cache = app.handle().clone();
    let task = tauri::async_runtime::spawn(async move {
        if let Some(cache) = app_for_cache.try_state::<crate::CacheState>() {
            cache.shrink_memory().await;
        }
    });
    tauri::async_runtime::block_on(task).unwrap();
}

#[test]
fn only_a_well_formed_traceparent_names_an_upstream_trace() {
    let id = "4bf92f3577b34da6a3ce929d0e0e4736";
    assert_eq!(
        super::upstream_trace_id(Some(&format!("00-{id}-00f067aa0ba902b7-01"))),
        Some(id)
    );
    for malformed in [
        format!("00-{id}-00f067aa0ba902b7-0\0"),
        format!("00-{id}-00f067aa0ba902b7-0z"),
        format!("00-{id}-00f067aa0ba902b7"),
        format!("00-{id}-00f067aa0ba902b7-01-"),
        "secret text".to_owned(),
    ] {
        assert_eq!(
            super::upstream_trace_id(Some(&malformed)),
            None,
            "{malformed:?}"
        );
    }
    assert_eq!(super::upstream_trace_id(None), None);
}

/// The bundled schema with a `runtimeLabel` of `declared` on users.
fn labelled(declared: &str) -> std::sync::Arc<cache_core::meta::Schema> {
    cache_core::meta::Schema::from_sdl(&format!(
        "{}\nextend type GraphqlUser {{ runtimeLabel: {declared} }}",
        cache_core::meta::BUNDLED_SCHEMA_SDL
    ))
    .unwrap()
}

const LABEL_QUERY: &str = "query { user { id runtimeLabel } }";

/// Writes a user with a label through `handle`.
async fn write_label(handle: &crate::engine::EngineHandle) {
    handle
        .write(crate::engine::WriteRequest {
            origin_op_id: None,
            registration: None,
            query: LABEL_QUERY.into(),
            operation_name: None,
            variables: serde_json::Map::new(),
            data: serde_json::json!({"user": {"id": "viewer", "runtimeLabel": "OTA"}}),
            identity: None,
        })
        .await
        .unwrap();
}

async fn label_hits(handle: &crate::engine::EngineHandle) -> bool {
    matches!(
        handle
            .read(
                None,
                LABEL_QUERY.into(),
                None,
                serde_json::Map::new(),
                vec![],
            )
            .await
            .unwrap(),
        crate::engine::ReadResultWire::Hit { .. }
    )
}

#[test]
fn an_older_builds_cache_upgrades_against_its_schema_file_and_the_file_goes() {
    pollster::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let written = labelled("String");
        let (storage, _, _) = super::open_cache(dir.path(), "scope", &written).unwrap();
        let handle = crate::engine::EngineHandle::with_schema(storage, None, written.clone());
        write_label(&handle).await;
        handle.shutdown().unwrap();
        // What an older build leaves: a storage 12 file, and the schema its
        // records were written under beside it.
        let database = cache_turso::TursoFileDatabase::new(dir.path().join("cache.turso")).unwrap();
        let mut storage = database.open("scope").unwrap();
        cache_turso::migration_test_hooks::rewrite_as_storage_12(&mut storage).unwrap();
        storage.try_close().unwrap();
        let legacy = dir.path().join("schema.json");
        std::fs::write(&legacy, serde_json::to_vec(written.artifact()).unwrap()).unwrap();

        // The bundle an OTA rollback returns to lacks the label; the file
        // says the records hold one, so they stay and keep answering.
        let bundled = cache_core::meta::bundled_schema();
        let (storage, adoption, _) = super::open_cache(dir.path(), "scope", &bundled).unwrap();
        assert_eq!(storage.upgraded_from_storage_version(), Some(12));
        assert_eq!(
            adoption.change,
            Some(cache_core::schema_change::Tier::Compatible)
        );
        assert_eq!(adoption.dropped_records, 0);
        assert!(!legacy.exists());
        let handle = crate::engine::EngineHandle::with_schema(storage, None, adoption.schema);
        assert!(label_hits(&handle).await);
        handle.shutdown().unwrap();
    });
}

#[test]
fn an_unreadable_schema_file_drops_the_records_it_described() {
    // The bundled guess at what wrote a cache is for one that left no
    // schema file; one it cannot read could name any older schema.
    pollster::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let written = labelled("String");
        let (storage, _, _) = super::open_cache(dir.path(), "scope", &written).unwrap();
        let handle = crate::engine::EngineHandle::with_schema(storage, None, written.clone());
        write_label(&handle).await;
        handle.shutdown().unwrap();
        let database = cache_turso::TursoFileDatabase::new(dir.path().join("cache.turso")).unwrap();
        let mut storage = database.open("scope").unwrap();
        cache_turso::migration_test_hooks::rewrite_as_storage_12(&mut storage).unwrap();
        storage.try_close().unwrap();
        std::fs::write(dir.path().join("schema.json"), b"{").unwrap();

        let (storage, adoption, _) = super::open_cache(dir.path(), "scope", &written).unwrap();
        assert_eq!(
            adoption.change,
            Some(cache_core::schema_change::Tier::Reset(
                cache_core::schema_change::ResetReason::Unreadable
            ))
        );
        let handle = crate::engine::EngineHandle::with_schema(storage, None, adoption.schema);
        assert!(!label_hits(&handle).await);
        handle.shutdown().unwrap();
    });
}

#[test]
fn a_build_that_retypes_a_field_opens_without_that_types_records() {
    // Native init used to refuse a build whose schema changed a stored
    // type's shape, leaving the webview on the network; now the type's
    // records go and the rest of the cache opens.
    pollster::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let written = labelled("String");
        let (storage, _, _) = super::open_cache(dir.path(), "scope", &written).unwrap();
        let handle = crate::engine::EngineHandle::with_schema(storage, None, written);
        write_label(&handle).await;
        assert!(label_hits(&handle).await);
        handle.shutdown().unwrap();

        let retyped = labelled("[String]");
        let (storage, adoption, _) = super::open_cache(dir.path(), "scope", &retyped).unwrap();
        let Some(cache_core::schema_change::Tier::Types { changed, .. }) = &adoption.change else {
            panic!("{:?}", adoption.change);
        };
        assert!(changed.contains("GraphqlUser"), "{changed:?}");
        assert!(adoption.dropped_records > 0);
        let handle = crate::engine::EngineHandle::with_schema(storage, None, adoption.schema);
        assert!(!label_hits(&handle).await);
        handle.install_schema(&retyped).await.unwrap();
        handle.shutdown().unwrap();
    });
}

#[test]
fn a_native_open_reports_what_it_did_to_the_cache() {
    pollster::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let written = labelled("String");
        let (storage, _, fresh) = super::open_cache(dir.path(), "scope", &written).unwrap();
        assert_eq!(fresh.change, "unchanged");
        assert!(!fresh.physical_reset);
        let handle = crate::engine::EngineHandle::with_schema(storage, None, written);
        write_label(&handle).await;
        handle.shutdown().unwrap();

        let retyped = labelled("[String]");
        let (storage, _, report) = super::open_cache(dir.path(), "scope", &retyped).unwrap();
        assert_eq!(report.change, "types");
        assert!(report.changed_types > 0);
        assert!(report.dropped_records > 0);
        assert!(!report.physical_reset);
        // The webview reads it as the worker's `schemaChange`.
        let wire = serde_json::to_value(&report).unwrap();
        assert_eq!(wire["change"], "types");
        assert_eq!(wire["physicalReset"], false);
        assert!(wire["changedTypes"].as_u64().unwrap() > 0);
        assert!(wire.get("resetReason").is_none());
        storage.try_close().unwrap();
    });
}

#[test]
fn a_file_replaced_as_it_opens_reports_its_replacement() {
    pollster::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let written = labelled("String");
        let (storage, _, _) = super::open_cache(dir.path(), "scope-1", &written).unwrap();
        let handle = crate::engine::EngineHandle::with_schema(storage, None, written.clone());
        write_label(&handle).await;
        handle.shutdown().unwrap();

        // Another scope's file cannot be opened, so the open replaces it.
        let (storage, adoption, report) =
            super::open_cache(dir.path(), "scope-2", &written).unwrap();
        assert!(report.physical_reset);
        let handle = crate::engine::EngineHandle::with_schema(storage, None, adoption.schema);
        assert!(!label_hits(&handle).await);
        handle.shutdown().unwrap();
    });
}

#[test]
fn a_cache_that_cannot_adopt_the_schema_in_place_reports_its_replacement() {
    pollster::block_on(async {
        let dir = tempfile::tempdir().unwrap();
        let written = labelled("String");
        let (storage, _, _) = super::open_cache(dir.path(), "scope", &written).unwrap();
        let handle = crate::engine::EngineHandle::with_schema(storage, None, written.clone());
        write_label(&handle).await;
        handle.shutdown().unwrap();
        cache_turso::migration_test_hooks::corrupt_next_adoption();

        let (storage, adoption, report) = super::open_cache(dir.path(), "scope", &written).unwrap();
        assert!(report.physical_reset);
        assert_eq!(report.change, "unchanged");
        let handle = crate::engine::EngineHandle::with_schema(storage, None, adoption.schema);
        assert!(!label_hits(&handle).await);
        handle.shutdown().unwrap();
    });
}

/// The bundle and the binary ship apart. An older bundle sends no
/// `background` and its writes keep today's order; an older binary has no
/// such argument, and Tauri drops a key a command does not declare, so its
/// writes keep today's order too. A read stands in for the older binary's
/// write: it declares no `background` either.
#[test]
fn background_writes_cross_both_older_pairings_unchanged() {
    let handle = crate::engine::EngineHandle::new(
        cache_turso::TursoStorage::open_in_memory("pairing-profile").unwrap(),
        None,
    );
    let app = tauri::test::mock_builder()
        .manage(crate::CacheState::with_cache(crate::InitializedCache {
            scope: "pairing-profile".into(),
            handle,
            webview_clients: Default::default(),
            any_untracked_client: false,
        }))
        .invoke_handler(tauri::generate_handler![
            super::graphql_cache_write,
            super::graphql_cache_read,
        ])
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let invoke = |command: &str, body: serde_json::Value| {
        tauri::test::get_ipc_response(
            &webview,
            tauri::webview::InvokeRequest {
                cmd: command.into(),
                callback: tauri::ipc::CallbackFn(0),
                error: tauri::ipc::CallbackFn(1),
                url: if cfg!(any(windows, target_os = "android")) {
                    "http://tauri.localhost"
                } else {
                    "tauri://localhost"
                }
                .parse()
                .unwrap(),
                body: tauri::ipc::InvokeBody::Json(body),
                headers: Default::default(),
                invoke_key: tauri::test::INVOKE_KEY.into(),
            },
        )
        .map(|response| response.deserialize::<serde_json::Value>().unwrap())
    };
    for (id, background) in [
        ("older-bundle", None),
        ("newer-bundle", Some(true)),
        ("newer-bundle-foreground", Some(false)),
    ] {
        let mut body =
            serde_json::json!({"query": "{ user { id } }", "data": {"user": {"id": id}}});
        if let Some(background) = background {
            body["background"] = background.into();
        }
        invoke("graphql_cache_write", body).expect("the write lands");
        let read = invoke(
            "graphql_cache_read",
            // What an older binary's write sees of a newer bundle's flag.
            serde_json::json!({"query": "{ user { id } }", "background": true}),
        )
        .expect("an undeclared key is ignored");
        assert_eq!(read["data"], serde_json::json!({"user": {"id": id}}));
    }
}

#[test]
fn sync_lanes_answer_every_saved_lane_through_the_invoke_handler() {
    use cache_core::store::SyncStorage;
    use cache_core::sync::SyncLaneRow;

    let mut storage = cache_turso::TursoStorage::open_in_memory("sync-lanes").unwrap();
    let rows = [
        (
            "documents-rest",
            r#"{"id":"documents-rest","resume":{"cursor":"c3"},"pages":3,"items":1500,"passStartedAt":"2026-11-02T11:00:00.000Z"}"#,
        ),
        (
            "tasks",
            r#"{"id":"tasks","pages":2,"items":40,"passStartedAt":"2026-11-02T11:00:00.000Z","completedAt":"2026-11-02T11:00:04.000Z","watermark":"2026-11-02T11:00:00.000Z"}"#,
        ),
        // Written by a build with another shape: the engine leaves it out.
        ("email-older", r#"{"pages":"many"}"#),
    ];
    pollster::block_on(async {
        for (id, state) in rows {
            let row = SyncLaneRow {
                id: id.to_owned(),
                state: state.to_owned(),
            };
            storage.save_sync_lane(row, Vec::new()).await.unwrap();
        }
    });
    let handle = crate::engine::EngineHandle::new(storage, None);
    let app = tauri::test::mock_builder()
        .manage(crate::CacheState::with_cache(crate::InitializedCache {
            scope: "sync-lanes".into(),
            handle,
            webview_clients: Default::default(),
            any_untracked_client: false,
        }))
        .invoke_handler(tauri::generate_handler![super::graphql_cache_sync_lanes])
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let webview = tauri::WebviewWindowBuilder::new(&app, "main", Default::default())
        .build()
        .unwrap();
    let lanes = tauri::test::get_ipc_response(
        &webview,
        tauri::webview::InvokeRequest {
            cmd: "graphql_cache_sync_lanes".into(),
            callback: tauri::ipc::CallbackFn(0),
            error: tauri::ipc::CallbackFn(1),
            url: if cfg!(any(windows, target_os = "android")) {
                "http://tauri.localhost"
            } else {
                "tauri://localhost"
            }
            .parse()
            .unwrap(),
            body: tauri::ipc::InvokeBody::Json(serde_json::json!({})),
            headers: Default::default(),
            invoke_key: tauri::test::INVOKE_KEY.into(),
        },
    )
    .expect("the read answers")
    .deserialize::<serde_json::Value>()
    .unwrap();

    // The shape `SyncLaneState` has in `sync-protocol.ts`.
    assert_eq!(
        lanes,
        serde_json::json!([
            {
                "id": "documents-rest",
                "resume": {"cursor": "c3"},
                "pages": 3,
                "items": 1500,
                "passStartedAt": "2026-11-02T11:00:00.000Z",
                "completedAt": null,
                "watermark": null,
            },
            {
                "id": "tasks",
                "resume": null,
                "pages": 2,
                "items": 40,
                "passStartedAt": "2026-11-02T11:00:00.000Z",
                "completedAt": "2026-11-02T11:00:04.000Z",
                "watermark": "2026-11-02T11:00:00.000Z",
            },
        ])
    );
}

#[test]
fn uncertain_commit_triggers_one_physical_reset_and_resumes_calendar_sync() {
    use cache_core::calendar::{
        CalendarCommit, CalendarFreshness, CalendarRangeRequest, CalendarSpan, CalendarSpanKind,
    };
    use cache_core::engine::authority::CacheAuthority;
    use std::sync::{Arc, Mutex};
    use tauri::{Listener, Manager};

    let dir = tempfile::tempdir().unwrap();
    let schema = labelled("String");
    let (storage, adoption, _) = super::open_cache(dir.path(), "profile", &schema).unwrap();

    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let sync = crate::sync::SyncRuns::default();
    let recovery = super::build_physical_reset_recovery(
        app.handle().clone(),
        dir.path().to_path_buf(),
        "profile".into(),
        &sync,
    );
    let authority_events_handle = app.handle().clone();
    let handle = crate::engine::EngineHandle::with_schema_and_recovery(
        storage,
        None,
        adoption.schema,
        Some(recovery),
    )
    .with_authority_listener("profile".into(), move |authority| {
        crate::emit_cache_event(
            &authority_events_handle,
            "graphql-cache://authority-changed",
            authority,
        );
    });
    let inspect = handle.clone();
    app.manage(crate::CacheState::with_cache(crate::InitializedCache {
        scope: "profile".into(),
        handle,
        webview_clients: Default::default(),
        any_untracked_client: false,
    }));

    let reset_events = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
    let reset_events_rx = Arc::clone(&reset_events);
    app.listen(crate::STORAGE_RESET_REQUIRED_EVENT, move |event| {
        reset_events_rx
            .lock()
            .unwrap()
            .push(serde_json::from_str(event.payload()).unwrap());
    });

    let ops_events = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
    let ops_events_rx = Arc::clone(&ops_events);
    app.listen(crate::OPS_AFFECTED_EVENT, move |event| {
        ops_events_rx
            .lock()
            .unwrap()
            .push(serde_json::from_str(event.payload()).unwrap());
    });

    let cache_changed_events = Arc::new(Mutex::new(Vec::<serde_json::Value>::new()));
    let cache_changed_rx = Arc::clone(&cache_changed_events);
    app.listen(crate::CACHE_CHANGED_EVENT, move |event| {
        cache_changed_rx
            .lock()
            .unwrap()
            .push(serde_json::from_str(event.payload()).unwrap());
    });

    let authority_events = Arc::new(Mutex::new(Vec::<CacheAuthority>::new()));
    let authority_events_rx = Arc::clone(&authority_events);
    app.listen("graphql-cache://authority-changed", move |event| {
        authority_events_rx
            .lock()
            .unwrap()
            .push(serde_json::from_str(event.payload()).unwrap());
    });

    let range_request = CalendarRangeRequest {
        start_ms: 1_000,
        end_ms: 2_000,
        start_day: 0,
        end_day: 0,
        event_key: None,
    };

    pollster::block_on(async {
        let before =
            super::graphql_cache_current_authority(app.state(), "profile".into(), None, None)
                .await
                .unwrap();

        // Seed a registered query and a calendar coverage interval.
        super::graphql_cache_write(
            app.handle().clone(),
            app.state(),
            Some(before.generation),
            None,
            Some(super::WriteRegistrationWire {
                op_id: "client-1:42".into(),
                entity_resolvers: vec![],
            }),
            LABEL_QUERY.into(),
            None,
            None,
            serde_json::json!({"user": {"id": "viewer-1", "runtimeLabel": "before"}}),
            Some("viewer-1".into()),
            None,
            None,
        )
        .await
        .unwrap();

        super::graphql_cache_calendar_commit(
            app.handle().clone(),
            app.state(),
            Some(before.generation),
            CalendarCommit {
                coverage: vec![CalendarSpan {
                    kind: CalendarSpanKind::Timed,
                    start: 1_000,
                    end: 2_000,
                }],
                freshness: Some(CalendarFreshness::Fresh),
                ..CalendarCommit::default()
            },
        )
        .await
        .unwrap();

        let seeded = super::graphql_cache_calendar_range(app.state(), range_request.clone(), None)
            .await
            .unwrap();
        let crate::engine::CalendarRangeResultWire::Range { result, .. } = seeded;
        assert!(result.gaps.is_empty(), "seeded window should be covered");
        assert_eq!(result.freshness, CalendarFreshness::Fresh);

        // Clear events observed during setup so assertions check only the fault + recovery.
        ops_events.lock().unwrap().clear();
        cache_changed_events.lock().unwrap().clear();
        authority_events.lock().unwrap().clear();

        let pre_reset_revision = inspect.current_revision().await.unwrap();

        // Inject an uncertain commit during a runtime write, matching the production fault.
        cache_turso::migration_test_hooks::fail_next_commit();
        let err = super::graphql_cache_write(
            app.handle().clone(),
            app.state(),
            Some(before.generation),
            None,
            None,
            LABEL_QUERY.into(),
            None,
            None,
            serde_json::json!({"user": {"id": "viewer-1", "runtimeLabel": "after"}}),
            Some("viewer-1".into()),
            None,
            None,
        )
        .await
        .expect_err("injected uncertain commit must fail the in-flight write");
        assert!(
            err.contains("transaction outcome is uncertain"),
            "unexpected error: {err}"
        );

        // Recovery ran once on lock release and notified webviews.
        let resets = reset_events.lock().unwrap().clone();
        assert_eq!(
            resets,
            vec![serde_json::json!({
                "epoch": 1,
                "resetReason": "storage-reset-required",
                "openOutcome": "reset-storage-uncertain",
            })]
        );
        let ops = ops_events.lock().unwrap().clone();
        assert!(
            ops.iter().any(|event| {
                event["opIds"]
                    .as_array()
                    .is_some_and(|ids| ids.iter().any(|id| id == "client-1:42"))
            }),
            "expected registered op to be invalidated on reset: {ops:?}"
        );
        let expected_reset_revision = pre_reset_revision.checked_successor().unwrap().to_string();
        let changed = cache_changed_events.lock().unwrap().clone();
        assert_eq!(
            changed,
            vec![serde_json::json!({
                "authorityGeneration": null,
                "revision": expected_reset_revision,
                "reset": true,
            })]
        );
        let authorities = authority_events.lock().unwrap().clone();
        assert_eq!(authorities.len(), 1);
        let recovered_generation = authorities[0].generation;
        assert_ne!(recovered_generation, before.generation);

        // A second tab's startup (`install_schema` + `current_authority`) succeeds on the fresh DB.
        inspect.install_schema(&schema).await.unwrap();
        let after =
            super::graphql_cache_current_authority(app.state(), "profile".into(), None, None)
                .await
                .unwrap();
        assert_eq!(after.generation, recovered_generation);

        // Calendar range read succeeds and reports the wiped range as a gap to resync.
        let after_reset =
            super::graphql_cache_calendar_range(app.state(), range_request.clone(), None)
                .await
                .unwrap();
        let crate::engine::CalendarRangeResultWire::Range { result, .. } = after_reset;
        assert_eq!(result.gaps.len(), 1, "wiped cache should request resync");
        assert_eq!(result.freshness, CalendarFreshness::Unknown);

        // Stale generation from before the reset is fenced; the new generation commits cleanly.
        assert!(
            super::graphql_cache_calendar_commit(
                app.handle().clone(),
                app.state(),
                Some(before.generation),
                CalendarCommit {
                    freshness: Some(CalendarFreshness::Fresh),
                    ..CalendarCommit::default()
                },
            )
            .await
            .is_err()
        );

        super::graphql_cache_calendar_commit(
            app.handle().clone(),
            app.state(),
            Some(recovered_generation),
            CalendarCommit {
                coverage: vec![CalendarSpan {
                    kind: CalendarSpanKind::Timed,
                    start: 1_000,
                    end: 2_000,
                }],
                freshness: Some(CalendarFreshness::Fresh),
                ..CalendarCommit::default()
            },
        )
        .await
        .unwrap();

        let resynced = super::graphql_cache_calendar_range(app.state(), range_request, None)
            .await
            .unwrap();
        let crate::engine::CalendarRangeResultWire::Range { result, .. } = resynced;
        assert!(
            result.gaps.is_empty(),
            "resynced window should be covered again"
        );
        assert_eq!(result.freshness, CalendarFreshness::Fresh);

        // Still only one reset event across the whole recovery.
        assert_eq!(reset_events.lock().unwrap().len(), 1);
    });

    drop(inspect);
    app.state::<crate::CacheState>().shutdown().unwrap();
}

#[test]
fn stale_pre_reset_rollback_cannot_discard_new_mutation_with_reused_id() {
    let dir = tempfile::tempdir().unwrap();
    let schema = labelled("String");
    let (storage, adoption, _) = super::open_cache(dir.path(), "profile", &schema).unwrap();

    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let sync = crate::sync::SyncRuns::default();
    let recovery = super::build_physical_reset_recovery(
        app.handle().clone(),
        dir.path().to_path_buf(),
        "profile".into(),
        &sync,
    );
    let handle = crate::engine::EngineHandle::with_schema_and_recovery(
        storage,
        None,
        adoption.schema,
        Some(recovery),
    );

    pollster::block_on(async {
        let mutation = "mutation Set($input: SetEntityPropertyInput!) { setEntityProperty(input: $input) { __typename id propertyDefinitionId } }";
        let variables =
            serde_json::json!({"input": {"entityId": "owner", "entityType": "DOCUMENT"}})
                .as_object()
                .unwrap()
                .clone();
        let pre_reset = handle
            .enqueue_optimistic_mutation(
                None,
                "00000000-0000-4000-8000-000000000001".into(),
                mutation.into(),
                Some("Set".into()),
                variables.clone(),
                serde_json::json!({"setEntityProperty": {"__typename": "GraphqlProperty", "id": "p-1", "propertyDefinitionId": "def-old"}}),
                vec![],
                vec![],
                vec![],
                1_000,
                "owner-1".into(),
                1_000,
                60_000,
                None,
                vec![],
                None,
            )
            .await
            .unwrap();
        let crate::engine::InitialMutationClaimWire::Claimed {
            mutation: old_claim,
        } = pre_reset.initial_claim
        else {
            panic!("expected pre-reset mutation to be claimed");
        };

        // Trigger physical reset on an uncertain commit.
        cache_turso::migration_test_hooks::fail_next_commit();
        assert!(
            handle
                .write(crate::engine::WriteRequest {
                    origin_op_id: None,
                    registration: None,
                    query: LABEL_QUERY.into(),
                    operation_name: None,
                    variables: serde_json::Map::new(),
                    data: serde_json::json!({"user": {"id": "viewer-1", "runtimeLabel": "boom"}}),
                    identity: Some("viewer-1".into()),
                })
                .await
                .is_err()
        );

        // Replacement DB reuses row ID 1 with the same owner.
        let post_reset = handle
            .enqueue_optimistic_mutation(
                None,
                "00000000-0000-4000-8000-000000000002".into(),
                mutation.into(),
                Some("Set".into()),
                variables,
                serde_json::json!({"setEntityProperty": {"__typename": "GraphqlProperty", "id": "p-2", "propertyDefinitionId": "def-new"}}),
                vec![],
                vec![],
                vec![],
                2_000,
                "owner-1".into(),
                2_000,
                60_000,
                None,
                vec![],
                None,
            )
            .await
            .unwrap();
        let crate::engine::InitialMutationClaimWire::Claimed {
            mutation: new_claim,
        } = post_reset.initial_claim
        else {
            panic!("expected post-reset mutation to be claimed");
        };
        assert_eq!(new_claim.transaction_id, old_claim.transaction_id);
        assert_ne!(new_claim.lease_generation, old_claim.lease_generation);

        // A stale rollback from before the reset must be rejected without touching the new row.
        let err = handle
            .rollback_optimistic_write(
                old_claim.transaction_id,
                "owner-1".into(),
                old_claim.lease_generation,
            )
            .await
            .expect_err("pre-reset rollback must not match post-reset claim");
        assert!(err.contains("stale claim"), "unexpected error: {err}");

        let queued = handle.inspect_mutations().await.unwrap();
        assert_eq!(queued.len(), 1);
        assert_eq!(queued[0].uuid, "00000000-0000-4000-8000-000000000002");
        assert_eq!(
            queued[0]
                .lease
                .as_ref()
                .map(|lease| lease.generation.as_str()),
            Some(new_claim.lease_generation.as_str())
        );

        // Settling with the post-reset lease generation succeeds.
        handle
            .rollback_optimistic_write(
                new_claim.transaction_id,
                "owner-1".into(),
                new_claim.lease_generation,
            )
            .await
            .unwrap();
        assert!(handle.inspect_mutations().await.unwrap().is_empty());
    });

    handle.shutdown().unwrap();
}

#[test]
fn failed_physical_reset_attempts_once_per_epoch_without_looping() {
    use std::sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    };

    let dir = tempfile::tempdir().unwrap();
    let schema = labelled("String");
    let (storage, adoption, _) = super::open_cache(dir.path(), "profile", &schema).unwrap();

    let reopen_calls = Arc::new(AtomicUsize::new(0));
    let reopen_calls_cb = Arc::clone(&reopen_calls);
    let outcomes = Arc::new(Mutex::new(Vec::<(u64, bool)>::new()));
    let outcomes_cb = Arc::clone(&outcomes);

    let handle = crate::engine::EngineHandle::with_schema_and_recovery(
        storage,
        None,
        adoption.schema,
        Some(crate::engine::PhysicalResetRecovery {
            authority_scope: Some("profile".into()),
            reopen: Box::new(move |_| {
                reopen_calls_cb.fetch_add(1, Ordering::SeqCst);
                Err("simulated reopen failure".into())
            }),
            on_reset: Box::new(move |outcome| {
                outcomes_cb
                    .lock()
                    .unwrap()
                    .push((outcome.epoch, outcome.recovered));
            }),
        }),
    );

    pollster::block_on(async {
        cache_turso::migration_test_hooks::fail_next_commit();
        let first_err = handle
            .write(crate::engine::WriteRequest {
                origin_op_id: None,
                registration: None,
                query: "{ user { id } }".into(),
                operation_name: None,
                variables: serde_json::Map::new(),
                data: serde_json::json!({"user": {"id": "viewer-1"}}),
                identity: Some("viewer-1".into()),
            })
            .await
            .expect_err("injected uncertain commit must fail");
        assert!(first_err.contains("transaction outcome is uncertain"));
        assert_eq!(reopen_calls.load(Ordering::SeqCst), 1);
        assert_eq!(*outcomes.lock().unwrap(), vec![(1, false)]);

        // Subsequent operations fail closed without repeating reopen or re-notifying.
        assert!(handle.current_authority("profile").await.is_err());
        assert!(handle.current_revision().await.is_err());
        assert!(
            handle
                .read(
                    None,
                    "{ user { id } }".into(),
                    None,
                    serde_json::Map::new(),
                    vec![],
                )
                .await
                .is_err()
        );
        assert_eq!(reopen_calls.load(Ordering::SeqCst), 1);
        assert_eq!(*outcomes.lock().unwrap(), vec![(1, false)]);

        // Memory-pressure and teardown paths stay safe when `engine` is `None`.
        handle.shrink_memory().await;
        assert_eq!(handle.teardown_client("dead").await, 0);
        assert_eq!(handle.teardown_ops_through(handle.op_watermark()).await, 0);
        assert_eq!(reopen_calls.load(Ordering::SeqCst), 1);
    });

    handle.shutdown().unwrap();
}

#[test]
fn physical_reset_preserves_retired_clients_and_monotonic_op_watermark() {
    let dir = tempfile::tempdir().unwrap();
    let schema = labelled("String");
    let (storage, adoption, _) = super::open_cache(dir.path(), "profile", &schema).unwrap();

    let app = tauri::test::mock_builder()
        .build(tauri::test::mock_context(tauri::test::noop_assets()))
        .unwrap();
    let sync = crate::sync::SyncRuns::default();
    let recovery = super::build_physical_reset_recovery(
        app.handle().clone(),
        dir.path().to_path_buf(),
        "profile".into(),
        &sync,
    );
    let handle = crate::engine::EngineHandle::with_schema_and_recovery(
        storage,
        None,
        adoption.schema,
        Some(recovery),
    );

    let write_viewer = |id: &str| crate::engine::WriteRequest {
        origin_op_id: None,
        registration: None,
        query: "{ user { id } }".into(),
        operation_name: None,
        variables: serde_json::Map::new(),
        data: serde_json::json!({ "user": { "id": id } }),
        identity: Some(id.into()),
    };

    pollster::block_on(async {
        handle.write(write_viewer("viewer-1")).await.unwrap();
        handle
            .read(
                Some("live:1".into()),
                "{ user { id } }".into(),
                None,
                serde_json::Map::new(),
                vec![],
            )
            .await
            .unwrap();
        handle
            .read(
                Some("dead:1".into()),
                "{ user { id } }".into(),
                None,
                serde_json::Map::new(),
                vec![],
            )
            .await
            .unwrap();
        assert_eq!(handle.teardown_client("dead").await, 1);
        let pre_reset_watermark = handle.op_watermark();
        assert!(pre_reset_watermark >= 2);

        cache_turso::migration_test_hooks::fail_next_commit();
        let err = handle
            .write(write_viewer("viewer-2"))
            .await
            .expect_err("injected uncertain commit must fail");
        assert!(err.contains("transaction outcome is uncertain"));

        // Reopened engine seeds fresh data; retired client must stay rejected
        // and must not advance the shared watermark.
        handle.write(write_viewer("viewer-3")).await.unwrap();
        handle
            .read(
                Some("dead:2".into()),
                "{ user { id } }".into(),
                None,
                serde_json::Map::new(),
                vec![],
            )
            .await
            .unwrap();
        assert_eq!(handle.op_watermark(), pre_reset_watermark);

        // Live client registers strictly above the pre-reset watermark so a
        // legacy teardown snapshot taken before recovery cannot remove it.
        handle
            .read(
                Some("live:2".into()),
                "{ user { id } }".into(),
                None,
                serde_json::Map::new(),
                vec![],
            )
            .await
            .unwrap();
        assert!(handle.op_watermark() > pre_reset_watermark);
        assert_eq!(handle.teardown_ops_through(pre_reset_watermark).await, 0);

        let updated = handle.write(write_viewer("viewer-4")).await.unwrap();
        assert_eq!(updated.affected_ops, vec!["live:2".to_string()]);
    });

    handle.shutdown().unwrap();
}
