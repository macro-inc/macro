//! Tauri command handlers — the IPC surface consumed by the webview
//! `CacheHost` (`apps/web/src/lib/graphql-cache/host/tauri-host.ts`).
//!
//! Lives in its own module because `#[tauri::command]` emits a
//! `#[macro_export]` helper macro whose crate-root re-import collides with
//! the function item when the command is defined directly in `lib.rs`.
//!
//! Errors cross the boundary as strings (the host rejects the pending call;
//! the exchange degrades to the network) — same contract as the browser
//! worker's `{ok: false, error}` responses.

use crate::engine::{
    AffectedOperationsResultWire, CalendarRangeResultWire, ClaimedMutationWire,
    CommitOptimisticWriteResultWire, DeferOptimisticWriteResultWire, EngineHandle,
    EnqueueOptimisticMutationResultWire, EntityFilterRequest, EntityFilterResult,
    MutationUpsertKindWire, PhysicalResetOutcome, PhysicalResetRecovery, ReadResultWire,
    RecordSelectionResultWire, RollbackOptimisticWriteResultWire, WriteRegistration, WriteRequest,
    WriteResultWire, reset_telemetry_fields,
};
use crate::sync::SyncRunOutcome;
use crate::{
    CacheState, InitializedCache, StorageResetRequiredEvent, emit_cache_changed,
    emit_cache_changed_with_hints, emit_mutation_settled, emit_ops_affected,
    emit_storage_reset_required, emit_sync_publication,
};
use cache_core::calendar::{CalendarCommit, CalendarRangeRequest};
use cache_core::entity_resolver::EntityResolver;
use cache_core::link_patch::{OptimisticLinkPatch, QueryRevalidation};
use cache_core::meta::Schema;
use cache_core::query_inspection::{CachedQueryInstance, CachedQueryVariant};
use cache_core::search::{SearchPage, SearchRequest};
use cache_core::sync::{SyncLaneState, SyncStartArgs};
use cache_core::{
    engine::HydrationScope,
    people::{
        ContextState, ContextUpdate, PeopleReferenceRequest, PeopleReferenceResult, PeopleSearch,
        PeopleSearchResult,
    },
};
use cache_turso::{SchemaAdoption, TursoFileDatabase, TursoStorage, TursoStorageError, Unrecorded};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tauri::{AppHandle, Manager, Runtime, State};

#[cfg(test)]
mod test;

type Variables = serde_json::Map<String, serde_json::Value>;

// This is an opaque correlation field, not a trusted parent context. Never log
// arbitrary IPC strings as trace metadata.
fn people_trace_correlation(value: Option<&str>) -> Option<&str> {
    value.filter(|value| {
        value.len() == 55
            && value
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() || byte == b'-')
    })
}

/// The trace id of a well-formed `traceparent`, for a receive span's
/// `upstream.trace_id`; `None` for anything else, since the iOS subscriber
/// panics on a NUL in a span field.
fn upstream_trace_id(traceparent: Option<&str>) -> Option<&str> {
    people_trace_correlation(traceparent)?.split('-').nth(1)
}

fn engine_handle(state: &State<'_, CacheState>) -> Result<EngineHandle, String> {
    state
        .cache
        .lock()
        .map_err(|_| "graphql cache state poisoned".to_string())?
        .initialized
        .as_ref()
        .map(|cache| cache.handle.clone())
        .ok_or_else(|| "graphql cache not initialized (call graphql_cache_init first)".to_string())
}

/// The handle for a read the webview may abandon: given `request_id`, the read
/// gives the engine back without reading if `graphql_cache_abandon` names it
/// before its turn.
fn reading_handle(
    state: &State<'_, CacheState>,
    request_id: Option<String>,
) -> Result<EngineHandle, String> {
    Ok(engine_handle(state)?.abandonable(request_id))
}

/// The webview stopped waiting for the read sent with `request_id`: if it has
/// not got the engine yet, it will skip reading when it does, so reads nobody
/// waits for do not hold the engine ahead of the ones somebody does. Says
/// whether the read was still running. Takes no engine lock. Older bundles
/// never send it; newer ones ignore its absence on older binaries.
#[tauri::command]
pub async fn graphql_cache_abandon(
    state: State<'_, CacheState>,
    request_id: String,
) -> Result<bool, String> {
    // Not through a cloned handle: shutdown fails while another handle lives.
    Ok(state
        .cache
        .lock()
        .map_err(|_| "graphql cache state poisoned".to_string())?
        .initialized
        .as_ref()
        .ok_or_else(|| "graphql cache not initialized (call graphql_cache_init first)".to_string())?
        .handle
        .abandon(&request_id))
}

/// Opens (or creates) the cache for `scope`. Idempotent for the same scope;
/// errors on a scope mismatch (parity with the browser worker `init`). The
/// database lives at `{app_data_dir}/graphql-cache/cache.turso`. Incompatible
/// or uncertain storage is physically replaced before opening.
#[tauri::command]
pub async fn graphql_cache_init<R: Runtime>(
    app: AppHandle<R>,
    webview: tauri::Webview<R>,
    state: State<'_, CacheState>,
    scope: String,
    hot_capacity: Option<u32>,
    client_id: Option<String>,
) -> Result<(), String> {
    // A pre-runtime-schema bundle may return after an OTA rollback. The
    // schema the cache stores keeps the definitions its records and queued
    // work need instead of reverting to only the metadata in the binary.
    let schema_sdl = cache_core::meta::BUNDLED_SCHEMA_SDL.to_owned();
    graphql_cache_init_with_schema(
        app,
        webview,
        state,
        scope,
        hot_capacity,
        schema_sdl,
        client_id,
        None,
    )
    .await
    .map(drop)
}

/// Parses bundle SDL while retaining native cache execution and native Turso storage.
/// The dedicated command prevents old binaries from silently ignoring the schema payload.
/// Resolves with what opening the cache did to it ([`SchemaInit`]), or null
/// when an earlier call opened it.
/// The span logs no error: one can quote the bundle's SDL. The webview records
/// the returned error, and the storage open logs its own.
#[tracing::instrument(
    name = "graphql_cache.ipc.receive",
    skip_all,
    fields(graphql_cache.ipc.command = "init", upstream.trace_id = upstream_trace_id(traceparent.as_deref()))
)]
#[tauri::command]
pub async fn graphql_cache_init_with_schema<R: Runtime>(
    app: AppHandle<R>,
    webview: tauri::Webview<R>,
    state: State<'_, CacheState>,
    scope: String,
    hot_capacity: Option<u32>,
    schema_sdl: String,
    client_id: Option<String>,
    traceparent: Option<String>,
) -> Result<Option<SchemaInit>, String> {
    let incoming = Schema::from_sdl(&schema_sdl).map_err(|e| e.to_string())?;
    let dir = app
        .path()
        .app_data_dir()
        .map_err(|e| e.to_string())?
        .join("graphql-cache");
    let webview_label = webview.label().to_owned();
    let (handle, report) = {
        let mut guard = state
            .cache
            .lock()
            .map_err(|_| "graphql cache state poisoned".to_string())?;
        if let Some(existing) = guard.initialized.as_ref() {
            if existing.scope != scope {
                return Err("graphql cache scope mismatch".into());
            }
            (existing.handle.clone(), None)
        } else {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            let (storage, adoption, report) = open_cache(&dir, &scope, &incoming)?;
            let events = app.clone();
            let recovery =
                build_physical_reset_recovery(app.clone(), dir.clone(), scope.clone(), &state.sync);
            let handle = EngineHandle::with_schema_and_recovery(
                storage,
                hot_capacity,
                adoption.schema,
                Some(recovery),
            )
            .with_authority_listener(scope.clone(), move |authority| {
                crate::emit_cache_event(&events, "graphql-cache://authority-changed", authority);
            });
            guard.initialized = Some(InitializedCache {
                scope,
                handle: handle.clone(),
                webview_clients: std::collections::HashMap::new(),
                any_untracked_client: false,
            });
            (handle, Some(report))
        }
    };
    handle.install_schema(&incoming).await?;
    // Register the webview's client only after schema installation succeeds,
    // and skip if `graphql_cache_teardown_client` already retired this client
    // (including on a cold start before `InitializedCache` was published).
    let retired_client = {
        let mut guard = state
            .cache
            .lock()
            .map_err(|_| "graphql cache state poisoned".to_string())?;
        let retired = client_id
            .as_deref()
            .is_some_and(|id| guard.is_client_retired(id));
        if let Some(cache) = guard.initialized.as_mut() {
            if let Some(client_id) = client_id {
                if retired {
                    Some(client_id)
                } else {
                    cache
                        .webview_clients
                        .entry(webview_label)
                        .or_default()
                        .insert(client_id);
                    None
                }
            } else {
                cache.any_untracked_client = true;
                None
            }
        } else {
            None
        }
    };
    if let Some(client_id) = retired_client {
        let _ = handle.teardown_client(&client_id).await;
    }
    Ok(report)
}

pub(crate) fn build_physical_reset_recovery<R: Runtime>(
    app: AppHandle<R>,
    dir: PathBuf,
    scope: String,
    sync: &crate::sync::SyncRuns,
) -> PhysicalResetRecovery {
    let recovery_dir = dir;
    let recovery_scope = scope.clone();
    let cancel_sync = sync.reset_canceller();
    let reset_events = app;
    PhysicalResetRecovery {
        authority_scope: Some(scope),
        reopen: Box::new(move |schema| {
            cancel_sync();
            let database = TursoFileDatabase::new(recovery_dir.join("cache.turso"))
                .map_err(|e| e.to_string())?;
            database.physical_reset().map_err(|e| e.to_string())?;
            let (storage, adoption, _report) = open_cache(&recovery_dir, &recovery_scope, schema)?;
            Ok((storage, adoption.schema))
        }),
        on_reset: Box::new(move |outcome: PhysicalResetOutcome| {
            let (reset_reason, open_outcome) = reset_telemetry_fields(outcome.reason);
            if outcome.recovered {
                tracing::warn!(
                    graphql_cache.epoch = outcome.epoch,
                    graphql_cache.physical_reset_reason = ?outcome.reason,
                    "graphql cache physically replaced latched storage and reopened"
                );
            } else {
                tracing::error!(
                    graphql_cache.epoch = outcome.epoch,
                    graphql_cache.physical_reset_reason = ?outcome.reason,
                    "graphql cache physical reset did not recover latched storage"
                );
            }
            emit_storage_reset_required(
                &reset_events,
                StorageResetRequiredEvent {
                    epoch: outcome.epoch,
                    reset_reason,
                    open_outcome,
                },
            );
            if outcome.recovered {
                emit_ops_affected(&reset_events, &outcome.affected_ops, None, None);
                emit_cache_changed(&reset_events, &outcome.revision, true, None);
                if let Some(authority) = outcome.authority {
                    crate::emit_cache_event(
                        &reset_events,
                        "graphql-cache://authority-changed",
                        authority,
                    );
                }
            }
        }),
    }
}

/// What opening the cache did to its records, for the webview: it records
/// `graphql_cache.schema_init` as the browser worker does, since spans of
/// this process stay on the device. Mirrors the worker's `schemaChange`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SchemaInit {
    /// `unchanged`, or the tier's name.
    pub change: &'static str,
    /// Why every record went, for a reset.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reset_reason: Option<&'static str>,
    /// The types whose records went, for the types tier.
    pub changed_types: usize,
    /// Records the change dropped.
    pub dropped_records: u64,
    /// Index documents the change left incomplete.
    pub incomplete_documents: u64,
    /// Queued writes whose overlays no longer fit.
    pub retired_overlays: u64,
    /// How long adopting the schema took.
    pub adopt_ms: u64,
    /// The file was replaced: it could not be opened, or the schema could
    /// not be adopted in it.
    pub physical_reset: bool,
    /// The storage version an older build left the file at, when it was
    /// upgraded in place.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub storage_upgraded_from: Option<u32>,
}

/// Where native builds before storage 13 kept, beside the cache file, the
/// GraphQL schema its records were written under. The file stores it now.
const LEGACY_SCHEMA_FILE: &str = "schema.json";

/// Opens the cache in `dir` for `scope` and brings its records and queued
/// writes to `incoming`, this webview's schema, returning the schema the
/// engine runs with and what the open did. A tier that fails or runs out of space resets the
/// cache; a corrupt file, an uncertain write, or a cache that cannot even
/// reset is replaced and opened empty. An older build's schema
/// file names what wrote a cache that stores no schema yet, and goes once the
/// cache stores one; a file that cannot be read names nothing, and the
/// records it described go.
pub(crate) fn open_cache(
    dir: &Path,
    scope: &str,
    incoming: &Arc<Schema>,
) -> Result<(TursoStorage, SchemaAdoption, SchemaInit), String> {
    let legacy = dir.join(LEGACY_SCHEMA_FILE);
    let unrecorded = match std::fs::read_to_string(&legacy) {
        Ok(json) => Schema::from_json(&json).map_or(Unrecorded::Unreadable, Unrecorded::Known),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Unrecorded::Guess,
        Err(_) => Unrecorded::Unreadable,
    };
    let database = TursoFileDatabase::new(dir.join("cache.turso")).map_err(|e| e.to_string())?;
    let (storage, replaced) = open_storage(&database, scope)?;
    let upgraded_from = storage.upgraded_from_storage_version();
    let opened = match adopt_schema(&storage, incoming, unrecorded) {
        Ok((adoption, report)) => (
            storage,
            adoption,
            SchemaInit {
                physical_reset: replaced,
                storage_upgraded_from: upgraded_from,
                ..report
            },
        ),
        Err(error) if error.requires_physical_reset() => {
            storage.try_close().map_err(|e| e.to_string())?;
            database.physical_reset().map_err(|e| e.to_string())?;
            tracing::warn!(
                graphql_cache.physical_reset_reason = ?error.physical_reset_reason(),
                "graphql cache replaced its file: the schema could not be adopted in it"
            );
            let (storage, _) = open_storage(&database, scope)?;
            let (adoption, report) =
                adopt_schema(&storage, incoming, Unrecorded::Guess).map_err(|e| e.to_string())?;
            (
                storage,
                adoption,
                SchemaInit {
                    physical_reset: true,
                    ..report
                },
            )
        }
        Err(error) => return Err(error.to_string()),
    };
    match std::fs::remove_file(&legacy) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(error = %error, "graphql cache kept an older build's schema file")
        }
    }
    Ok(opened)
}

/// Opens the cache file for `scope`, replacing it when it is incompatible or
/// uncertain, and says whether it did; a replacement logs why. A file an
/// older build wrote at an earlier storage version is
/// upgraded in place first; the span records the version it came from, and an
/// event reports it with the open's duration, since the native subscriber
/// prints events, not span fields recorded late.
#[tracing::instrument(
    name = "graphql_cache.native.open",
    skip_all,
    fields(graphql_cache.storage.upgraded_from = tracing::field::Empty),
    err
)]
fn open_storage(database: &TursoFileDatabase, scope: &str) -> Result<(TursoStorage, bool), String> {
    let started = std::time::Instant::now();
    let (storage, replaced) = match database.open(scope) {
        Ok(storage) => (storage, false),
        Err(error) if error.requires_physical_reset() => {
            database.physical_reset().map_err(|e| e.to_string())?;
            tracing::warn!(
                graphql_cache.physical_reset_reason = ?error.physical_reset_reason(),
                "graphql cache replaced a file it could not open"
            );
            (database.open(scope).map_err(|e| e.to_string())?, true)
        }
        Err(error) => return Err(error.to_string()),
    };
    if let Some(version) = storage.upgraded_from_storage_version() {
        tracing::Span::current().record("graphql_cache.storage.upgraded_from", version);
        tracing::info!(
            graphql_cache.storage.upgraded_from = version,
            graphql_cache.storage.open_ms =
                u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            "graphql cache storage upgraded in place"
        );
    }
    Ok((storage, replaced))
}

/// Brings an opened cache to `incoming` (`TursoStorage::adopt_schema`),
/// returning the adoption and its report for the webview. The span records
/// the tier and what it dropped; a change also logs an event with its
/// duration, since the native subscriber prints events, not span fields
/// recorded late.
#[tracing::instrument(
    name = "graphql_cache.native.adopt_schema",
    skip_all,
    fields(
        graphql_cache.schema.change = tracing::field::Empty,
        graphql_cache.schema.reset_reason = tracing::field::Empty,
        graphql_cache.schema.changed_types = tracing::field::Empty,
        graphql_cache.schema.dropped_records = tracing::field::Empty,
        graphql_cache.schema.incomplete_documents = tracing::field::Empty,
        graphql_cache.schema.retired_overlays = tracing::field::Empty,
    ),
    err
)]
fn adopt_schema(
    storage: &TursoStorage,
    incoming: &Arc<Schema>,
    unrecorded: Unrecorded,
) -> Result<(SchemaAdoption, SchemaInit), TursoStorageError> {
    let started = std::time::Instant::now();
    let adoption = storage.adopt_schema(
        incoming,
        &soup_filter_cache_adapter::projection_inputs(),
        unrecorded,
    )?;
    let changed_types = match &adoption.change {
        Some(cache_core::schema_change::Tier::Types { changed, .. }) => changed.len(),
        Some(_) | None => 0,
    };
    let reset_reason = adoption.reset_reason().map(<&'static str>::from);
    let span = tracing::Span::current();
    span.record("graphql_cache.schema.change", adoption.outcome());
    if let Some(reason) = reset_reason {
        span.record("graphql_cache.schema.reset_reason", reason);
    }
    span.record("graphql_cache.schema.changed_types", changed_types);
    span.record(
        "graphql_cache.schema.dropped_records",
        adoption.dropped_records,
    );
    span.record(
        "graphql_cache.schema.incomplete_documents",
        adoption.incomplete_documents,
    );
    span.record(
        "graphql_cache.schema.retired_overlays",
        adoption.retired_overlays,
    );
    let adopt_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    if adoption.change.is_some() {
        tracing::info!(
            graphql_cache.schema.change = adoption.outcome(),
            graphql_cache.schema.reset_reason = reset_reason,
            graphql_cache.schema.changed_types = changed_types,
            graphql_cache.schema.dropped_records = adoption.dropped_records,
            graphql_cache.schema.incomplete_documents = adoption.incomplete_documents,
            graphql_cache.schema.retired_overlays = adoption.retired_overlays,
            graphql_cache.schema.adopt_ms = adopt_ms,
            "graphql cache brought to a new GraphQL schema"
        );
    }
    let report = SchemaInit {
        change: adoption.outcome(),
        reset_reason,
        changed_types,
        dropped_records: adoption.dropped_records,
        incomplete_documents: adoption.incomplete_documents,
        retired_overlays: adoption.retired_overlays,
        adopt_ms,
        physical_reset: false,
        storage_upgraded_from: None,
    };
    Ok((adoption, report))
}

/// Returns the current in-memory cache revision as a decimal string.
#[tauri::command]
pub async fn graphql_cache_current_revision(
    state: State<'_, CacheState>,
) -> Result<String, String> {
    Ok(engine_handle(&state)?.current_revision().await?.to_string())
}

/// Returns the durable cache generation, initializing it when absent.
#[tauri::command]
pub async fn graphql_cache_current_storage_generation(
    state: State<'_, CacheState>,
) -> Result<String, String> {
    engine_handle(&state)?.current_storage_generation().await
}

/// Capture the durable permission generation before obtaining response content.
#[tracing::instrument(
    name = "graphql_cache.ipc.receive",
    skip_all,
    fields(graphql_cache.ipc.command = "current-authority", upstream.trace_id = traceparent.as_deref().and_then(|parent| parent.split('-').nth(1))),
    err
)]
#[tauri::command]
pub async fn graphql_cache_current_authority(
    state: State<'_, CacheState>,
    identity: String,
    traceparent: Option<String>,
    request_id: Option<String>,
) -> Result<cache_core::engine::authority::CacheAuthority, String> {
    reading_handle(&state, request_id)?
        .current_authority(&identity)
        .await
}

/// Apply a fresh permission proof under the cache owner's mutation lock.
#[tracing::instrument(
    name = "graphql_cache.ipc.receive",
    skip_all,
    fields(graphql_cache.ipc.command = "transition-authority", upstream.trace_id = traceparent.as_deref().and_then(|parent| parent.split('-').nth(1))),
    err
)]
#[tauri::command]
pub async fn graphql_cache_transition_authority<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    identity: String,
    expected: uuid::Uuid,
    policy: String,
    traceparent: Option<String>,
) -> Result<crate::engine::AuthorityTransitionWire, String> {
    let result = engine_handle(&state)?
        .transition_authority(&identity, expected, policy)
        .await?;
    if result.changed {
        emit_ops_affected(
            &app,
            &result.affected_ops,
            None,
            Some(result.authority.generation.to_string()).as_deref(),
        );
        emit_cache_changed(
            &app,
            &result.revision,
            false,
            Some(result.authority.generation.to_string()).as_deref(),
        );
    }
    Ok(result)
}

/// Attempts a cache read; registers `op_id` as active when given.
#[tracing::instrument(
    name = "graphql_cache.ipc.receive",
    skip_all,
    fields(graphql_cache.ipc.command = "read", upstream.trace_id = traceparent.as_deref().and_then(|parent| parent.split('-').nth(1))),
    err
)]
#[expect(
    clippy::too_many_arguments,
    reason = "Tauri command fields preserve the existing flat IPC wire contract"
)]
#[tauri::command]
pub async fn graphql_cache_read(
    state: State<'_, CacheState>,
    op_id: Option<String>,
    query: String,
    operation_name: Option<String>,
    variables: Option<Variables>,
    entity_resolvers: Option<Vec<EntityResolver>>,
    traceparent: Option<String>,
    request_id: Option<String>,
) -> Result<ReadResultWire, String> {
    reading_handle(&state, request_id)?
        .read(
            op_id,
            query,
            operation_name,
            variables.unwrap_or_default(),
            entity_resolvers.unwrap_or_default(),
        )
        .await
}

/// Incrementally project an ordinary query through cache-core.
#[tracing::instrument(
    name = "graphql_cache.ipc.receive",
    skip_all,
    fields(graphql_cache.ipc.command = "watch", upstream.trace_id = traceparent.as_deref().and_then(|parent| parent.split('-').nth(1))),
    err
)]
#[expect(
    clippy::too_many_arguments,
    reason = "Tauri command fields preserve the existing flat IPC wire contract"
)]
#[tauri::command]
pub async fn graphql_cache_watch(
    state: State<'_, CacheState>,
    op_id: String,
    query: String,
    operation_name: Option<String>,
    variables: Option<Variables>,
    entity_resolvers: Option<Vec<EntityResolver>>,
    since: Option<String>,
    traceparent: Option<String>,
    request_id: Option<String>,
) -> Result<cache_core::engine::watch_query::QueryUpdate, String> {
    reading_handle(&state, request_id)?
        .watch(
            op_id,
            query,
            operation_name,
            variables.unwrap_or_default(),
            entity_resolvers.unwrap_or_default(),
            since,
        )
        .await
}

/// Projects explicit normalized entity keys without scanning storage.
#[tauri::command]
pub async fn graphql_cache_read_records_by_keys(
    state: State<'_, CacheState>,
    document: String,
    fragment_name: String,
    keys: Vec<String>,
    request_id: Option<String>,
) -> Result<RecordSelectionResultWire, String> {
    reading_handle(&state, request_id)?
        .read_records_by_keys(document, fragment_name, keys)
        .await
}

/// Searches the compact cache projection without scanning normalized records.
#[tauri::command]
pub async fn graphql_cache_search(
    state: State<'_, CacheState>,
    request: SearchRequest,
    request_id: Option<String>,
) -> Result<SearchPage, String> {
    reading_handle(&state, request_id)?.search(request).await
}

/// Read local person-context publication. A distinct command makes OTA capability explicit.
#[tauri::command]
#[tracing::instrument(skip_all, fields(upstream_traceparent = people_trace_correlation(traceparent.as_deref())), err)]
pub async fn graphql_cache_people_context(
    state: State<'_, CacheState>,
    scope: HydrationScope,
    traceparent: Option<String>,
    request_id: Option<String>,
) -> Result<ContextState, String> {
    reading_handle(&state, request_id)?
        .people_context(scope)
        .await
}

/// Persist one scoped local-context batch. JS publishes hydration-only hints.
#[tauri::command]
#[tracing::instrument(skip_all, fields(upstream_traceparent = people_trace_correlation(traceparent.as_deref())), err)]
pub async fn graphql_cache_people_update(
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    update: ContextUpdate,
    traceparent: Option<String>,
) -> Result<WriteResultWire, String> {
    let result = engine_handle(&state)?
        .with_generation(generation)
        .people_update(update)
        .await?;
    Ok(result)
}

/// Rank current-account people before the result limit.
#[tauri::command]
#[tracing::instrument(skip_all, fields(upstream_traceparent = people_trace_correlation(traceparent.as_deref())), err)]
pub async fn graphql_cache_people_search(
    state: State<'_, CacheState>,
    request: PeopleSearch,
    traceparent: Option<String>,
    request_id: Option<String>,
) -> Result<PeopleSearchResult, String> {
    reading_handle(&state, request_id)?
        .people_search(request)
        .await
}

/// Read one bounded contact membership window without exposing names.
#[tauri::command]
#[tracing::instrument(skip_all, fields(upstream_traceparent = people_trace_correlation(traceparent.as_deref())))]
pub async fn graphql_cache_contact_snapshot(
    state: State<'_, CacheState>,
    request: cache_core::people::sync::ContactSnapshotRequest,
    traceparent: Option<String>,
) -> Result<cache_core::people::sync::ContactSnapshot, String> {
    engine_handle(&state)?.contact_snapshot(request).await
}

/// Apply authoritative requested-ID omissions, never omissions from a page scan.
#[tauri::command]
#[tracing::instrument(skip_all, fields(upstream_traceparent = people_trace_correlation(traceparent.as_deref())))]
pub async fn graphql_cache_contact_reconcile<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    request: cache_core::people::sync::ContactReconcile,
    traceparent: Option<String>,
) -> Result<WriteResultWire, String> {
    let result = engine_handle(&state)?
        .with_generation(generation)
        .contact_reconcile(request)
        .await?;
    emit_ops_affected(
        &app,
        &result.affected_ops,
        result.field_changes.as_ref(),
        generation_tag(generation).as_deref(),
    );
    if result.revision_advanced {
        emit_cache_changed_with_hints(
            &app,
            &result.revision,
            result.reset,
            result.search_changed_buckets.as_ref(),
            None,
            generation_tag(generation).as_deref(),
        );
    }
    Ok(result)
}

/// Execute a read in local storage; query text and people are never traced.
#[tauri::command]
#[tracing::instrument(skip_all, fields(upstream_traceparent = people_trace_correlation(traceparent.as_deref())))]
pub async fn graphql_cache_people_read_sql(
    state: State<'_, CacheState>,
    request: cache_core::people::sql::PeopleSqlRequest,
    traceparent: Option<String>,
) -> Result<cache_core::people::sql::PeopleSqlResult, String> {
    engine_handle(&state)?.people_read_sql(request).await
}

/// Resolve scoped label evidence, never a complete in-memory people catalog.
#[tauri::command]
#[tracing::instrument(skip_all, fields(upstream_traceparent = people_trace_correlation(traceparent.as_deref()), label_count = request.labels.len()), err)]
pub async fn graphql_cache_people_resolve_references(
    state: State<'_, CacheState>,
    request: PeopleReferenceRequest,
    traceparent: Option<String>,
) -> Result<PeopleReferenceResult, String> {
    engine_handle(&state)?
        .people_resolve_references(request)
        .await
}

/// Evaluates Soup filters over native projections, including cached Mail pages.
#[tauri::command]
#[tracing::instrument(
    name = "graphql_cache.native.entity_filter",
    skip_all,
    fields(graphql_cache.ipc.command = "entity_filter", upstream.trace_id = traceparent.as_deref().and_then(|parent| parent.split('-').nth(1))),
    err
)]
pub async fn graphql_cache_entity_filter(
    state: State<'_, CacheState>,
    request: EntityFilterRequest,
    traceparent: Option<String>,
    request_id: Option<String>,
) -> Result<EntityFilterResult, String> {
    // Releasing a live view frees its slot, so it is never abandoned.
    let releases = request.live_query.as_ref().is_some_and(|live| live.release);
    reading_handle(&state, request_id.filter(|_| !releases))?
        .entity_filter(request)
        .await
}

/// [`graphql_cache_entity_filter`] for pages that may name a live-view row
/// shape (`liveQuery.row`). A separate command, so a page on a binary
/// without row shapes finds it missing and asks for selected records.
#[tauri::command]
#[tracing::instrument(
    name = "graphql_cache.native.entity_filter",
    skip_all,
    fields(graphql_cache.ipc.command = "entity_filter_rows", graphql_cache.live_query.row = request.live_query.as_ref().and_then(|live| live.row).map(soup_filter_cache_adapter::live_query::LiveRowName::as_str), upstream.trace_id = upstream_trace_id(traceparent.as_deref())),
    err
)]
pub async fn graphql_cache_entity_filter_rows(
    state: State<'_, CacheState>,
    request: EntityFilterRequest,
    traceparent: Option<String>,
    request_id: Option<String>,
) -> Result<EntityFilterResult, String> {
    let releases = request.live_query.as_ref().is_some_and(|live| live.release);
    reading_handle(&state, request_id.filter(|_| !releases))?
        .entity_filter(request)
        .await
}

/// Reads a registered live view without resending its selection and predicate.
#[tauri::command]
#[tracing::instrument(
    name = "graphql_cache.native.entity_filter_resume",
    skip_all,
    fields(graphql_cache.ipc.command = "entity_filter_resume", upstream.trace_id = traceparent.as_deref().and_then(|parent| parent.split('-').nth(1)), graphql_cache.live_query.retained = tracing::field::Empty),
    err
)]
pub async fn graphql_cache_entity_filter_resume(
    state: State<'_, CacheState>,
    id: String,
    registration_id: cache_core::engine::live_query::LiveQueryRegistration,
    since: Option<String>,
    traceparent: Option<String>,
    request_id: Option<String>,
) -> Result<Option<crate::engine::LiveQueryResult>, String> {
    let update = reading_handle(&state, request_id)?
        .resume_entity_filter(id, registration_id, since)
        .await?;
    tracing::Span::current().record("graphql_cache.live_query.retained", update.is_some());
    Ok(update)
}

/// Answers a calendar viewport from the native range index.
#[tauri::command]
pub async fn graphql_cache_calendar_range(
    state: State<'_, CacheState>,
    request: CalendarRangeRequest,
    request_id: Option<String>,
) -> Result<CalendarRangeResultWire, String> {
    reading_handle(&state, request_id)?
        .calendar_range(request)
        .await
}

/// Applies fetched coverage, delta deletions, and sync state, then
/// broadcasts the deleted records to every webview like a write.
#[tauri::command]
pub async fn graphql_cache_calendar_commit<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    commit: CalendarCommit,
) -> Result<WriteResultWire, String> {
    let result = engine_handle(&state)?
        .with_generation(generation)
        .calendar_commit(commit)
        .await?;
    emit_ops_affected(
        &app,
        &result.affected_ops,
        result.field_changes.as_ref(),
        generation_tag(generation).as_deref(),
    );
    if result.revision_advanced {
        emit_cache_changed_with_hints(
            &app,
            &result.revision,
            result.reset,
            result.search_changed_buckets.as_ref(),
            result.unchanged_views.as_ref(),
            generation_tag(generation).as_deref(),
        );
    }
    Ok(result)
}

/// Active-query registration installed by a network write.
#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WriteRegistrationWire {
    /// Host operation id.
    pub op_id: String,
    /// Synthetic read relations used by the query.
    #[serde(default)]
    pub entity_resolvers: Vec<EntityResolver>,
}

/// Normalizes and stores a network response; broadcasts affected operations
/// to every webview.
#[tracing::instrument(
    name = "graphql_cache.ipc.receive",
    skip_all,
    fields(graphql_cache.ipc.command = "write", upstream.trace_id = traceparent.as_deref().and_then(|parent| parent.split('-').nth(1))),
    err
)]
#[tauri::command]
pub async fn graphql_cache_write<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    origin_op_id: Option<String>,
    registration: Option<WriteRegistrationWire>,
    query: String,
    operation_name: Option<String>,
    variables: Option<Variables>,
    data: serde_json::Value,
    identity: Option<String>,
    background: Option<bool>,
    traceparent: Option<String>,
) -> Result<WriteResultWire, String> {
    let handle = engine_handle(&state)?.with_generation(generation);
    let request = WriteRequest {
        origin_op_id,
        registration: registration.map(|registration| WriteRegistration {
            op_id: registration.op_id,
            entity_resolvers: registration.entity_resolvers,
        }),
        query,
        operation_name,
        variables: variables.unwrap_or_default(),
        data,
        identity,
    };
    // Older bundles leave it out and keep today's order.
    let result = if background.unwrap_or(false) {
        handle.write_in_background(request).await?
    } else {
        handle.write(request).await?
    };
    emit_ops_affected(
        &app,
        &result.affected_ops,
        result.field_changes.as_ref(),
        generation_tag(generation).as_deref(),
    );
    if result.revision_advanced {
        emit_cache_changed_with_hints(
            &app,
            &result.revision,
            result.reset,
            result.search_changed_buckets.as_ref(),
            result.unchanged_views.as_ref(),
            generation_tag(generation).as_deref(),
        );
    }
    Ok(result)
}

/// Result of hydrating a response without returning cache-only fields.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HydrationResultWire {
    /// At least one non-cache-only field was projected.
    Data {
        /// Windows proven unchanged by the engine.
        #[serde(rename = "unchangedViews")]
        unchanged_views: Vec<String>,
        /// Quick Access buckets whose searchable or materialized fields changed.
        #[serde(rename = "searchChangedBuckets")]
        search_changed_buckets: std::collections::BTreeSet<String>,
        /// Projected GraphQL response data.
        data: serde_json::Value,
        /// Revision installed by the hydration write.
        revision: String,
        /// Whether this hydration changed the effective cache view.
        #[serde(rename = "revisionAdvanced")]
        revision_advanced: bool,
    },
    /// Every response field was cache-only.
    Void {
        /// Windows proven unchanged by the engine.
        #[serde(rename = "unchangedViews")]
        unchanged_views: Vec<String>,
        /// Quick Access buckets whose searchable or materialized fields changed.
        #[serde(rename = "searchChangedBuckets")]
        search_changed_buckets: std::collections::BTreeSet<String>,
        /// Revision installed by the hydration write.
        revision: String,
        /// Whether this hydration changed the effective cache view.
        #[serde(rename = "revisionAdvanced")]
        revision_advanced: bool,
    },
}

/// Normalizes and stores a background hydration response and returns only
/// fields not marked `@cacheOnly`. Ordinary hydration remains silent to
/// foreground subscribers; identity-changing resets are still broadcast.
#[tracing::instrument(
    name = "graphql_cache.ipc.receive",
    skip_all,
    fields(graphql_cache.ipc.command = "hydrate", upstream.trace_id = traceparent.as_deref().and_then(|parent| parent.split('-').nth(1))),
    err
)]
#[expect(
    clippy::too_many_arguments,
    reason = "Tauri command fields preserve the existing flat IPC wire contract"
)]
#[tauri::command]
pub async fn graphql_cache_hydrate<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    query: String,
    operation_name: Option<String>,
    variables: Option<Variables>,
    data: serde_json::Value,
    identity: Option<String>,
    traceparent: Option<String>,
) -> Result<HydrationResultWire, String> {
    let result = engine_handle(&state)?
        .with_generation(generation)
        .hydrate_query(
            query,
            operation_name,
            variables.unwrap_or_default(),
            data,
            identity,
            None,
        )
        .await?;
    if result.write_result.reset {
        emit_ops_affected(
            &app,
            &result.write_result.affected_ops,
            None,
            generation_tag(generation).as_deref(),
        );
        if result.write_result.revision_advanced {
            emit_cache_changed(
                &app,
                &result.write_result.revision,
                result.write_result.reset,
                generation_tag(generation).as_deref(),
            );
        }
    }
    Ok(hydration_result(result))
}

/// Required scoped-admission inputs for background responses. Kept separate
/// from the deployed unscoped command so old binaries cannot ignore a guard.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScopedHydrationRequest {
    query: String,
    operation_name: Option<String>,
    variables: Option<Variables>,
    data: serde_json::Value,
    identity: Option<String>,
    hydration_scope: cache_core::engine::HydrationScope,
}

/// Admits a background response without switching account or data generation.
#[tracing::instrument(
    name = "graphql_cache.ipc.receive",
    skip_all,
    fields(graphql_cache.ipc.command = "hydrate_scoped", upstream.trace_id = traceparent.as_deref().and_then(|parent| parent.split('-').nth(1))),
    err
)]
#[tauri::command]
pub async fn graphql_cache_hydrate_scoped(
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    request: ScopedHydrationRequest,
    traceparent: Option<String>,
) -> Result<HydrationResultWire, String> {
    let result = engine_handle(&state)?
        .with_generation(generation)
        .hydrate_query(
            request.query,
            request.operation_name,
            request.variables.unwrap_or_default(),
            request.data,
            request.identity,
            Some(request.hydration_scope),
        )
        .await?;
    Ok(hydration_result(result))
}

fn hydration_result(result: crate::engine::HydrationWriteResultWire) -> HydrationResultWire {
    match result.data {
        Some(data) => HydrationResultWire::Data {
            unchanged_views: result.unchanged_views,
            search_changed_buckets: result.search_changed_buckets,
            data,
            revision: result.write_result.revision,
            revision_advanced: result.write_result.revision_advanced,
        },
        None => HydrationResultWire::Void {
            unchanged_views: result.unchanged_views,
            search_changed_buckets: result.search_changed_buckets,
            revision: result.write_result.revision,
            revision_advanced: result.write_result.revision_advanced,
        },
    }
}

/// Durably queues an optimistic mutation and attempts to claim the strict
/// queue head before broadcasting visible changes to every webview.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn graphql_cache_enqueue_optimistic_mutation<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    origin_op_id: Option<String>,
    uuid: String,
    query: String,
    operation_name: Option<String>,
    variables: Option<Variables>,
    data: serde_json::Value,
    task_dependency_recipe: Option<cache_core::task_dependency::TaskDependencyRecipe>,
    link_patches: Option<Vec<OptimisticLinkPatch>>,
    revalidations: Option<Vec<QueryRevalidation>>,
    identity_bindings: Option<Vec<cache_core::identity::IdentityBinding>>,
    created_at_ms: i64,
    owner: String,
    now_ms: i64,
    lease_expires_at_ms: i64,
    client_metadata: Option<serde_json::Value>,
    uncertain_calendar_event_keys: Option<Vec<String>>,
) -> Result<EnqueueOptimisticMutationResultWire, String> {
    let result = engine_handle(&state)?
        .with_generation(generation)
        .enqueue_optimistic_mutation(
            origin_op_id,
            uuid.clone(),
            query,
            operation_name,
            variables.unwrap_or_default(),
            data,
            link_patches.unwrap_or_default(),
            revalidations.unwrap_or_default(),
            identity_bindings.unwrap_or_default(),
            created_at_ms,
            owner,
            now_ms,
            lease_expires_at_ms,
            client_metadata,
            uncertain_calendar_event_keys.unwrap_or_default(),
            task_dependency_recipe,
        )
        .await?;
    emit_ops_affected(
        &app,
        &result.result.affected_ops,
        result.result.field_changes.as_ref(),
        generation_tag(generation).as_deref(),
    );
    if result.result.revision_advanced {
        emit_cache_changed(
            &app,
            &result.result.revision,
            result.result.reset,
            generation_tag(generation).as_deref(),
        );
    }
    if let MutationUpsertKindWire::ReplacedPending {
        removed_transaction_id,
    } = &result.upsert_kind
    {
        emit_mutation_settled(
            &app,
            removed_transaction_id.clone(),
            Some(uuid.clone()),
            "superseded",
            None,
            None,
            Some(result.transaction_id.clone()),
        );
    }
    Ok(result)
}

/// One field-only response-key path segment for query inspection.
#[derive(Debug, Deserialize)]
pub struct InspectionPathSegment {
    /// Generated GraphQL response key (alias when present).
    pub field: String,
}

/// Recovers cached query variables without materializing each variant.
#[tauri::command]
pub async fn graphql_cache_inspect_query_variants(
    state: State<'_, CacheState>,
    query: String,
    operation_name: Option<String>,
    path: Vec<InspectionPathSegment>,
    request_id: Option<String>,
) -> Result<Vec<CachedQueryVariant>, String> {
    reading_handle(&state, request_id)?
        .inspect_query_variants(
            query,
            operation_name,
            path.into_iter().map(|segment| segment.field).collect(),
        )
        .await
}

/// Enumerates and materializes cached variants of one generated query field.
#[tauri::command]
pub async fn graphql_cache_inspect_query(
    state: State<'_, CacheState>,
    query: String,
    operation_name: Option<String>,
    path: Vec<InspectionPathSegment>,
    variable_filters: Option<Vec<serde_json::Map<String, serde_json::Value>>>,
    request_id: Option<String>,
) -> Result<Vec<CachedQueryInstance>, String> {
    reading_handle(&state, request_id)?
        .inspect_query(
            query,
            operation_name,
            path.into_iter().map(|segment| segment.field).collect(),
            variable_filters.unwrap_or_default(),
        )
        .await
}

/// Claims the oldest runnable queued mutation.
#[tauri::command]
pub async fn graphql_cache_claim_next_mutation(
    state: State<'_, CacheState>,
    owner: String,
    now_ms: i64,
    lease_expires_at_ms: i64,
) -> Result<Option<ClaimedMutationWire>, String> {
    engine_handle(&state)?
        .claim_next_mutation(owner, now_ms, lease_expires_at_ms)
        .await
}

/// Retains a retryable queued mutation and releases its lease.
#[tauri::command]
pub async fn graphql_cache_defer_optimistic_write<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    transaction_id: String,
    lease_owner: String,
    lease_generation: String,
    next_attempt_at_ms: i64,
    error: String,
    server_failure: Option<bool>,
) -> Result<DeferOptimisticWriteResultWire, String> {
    let settlement_transaction_id = transaction_id.clone();
    let result = engine_handle(&state)?
        .defer_optimistic_write(
            transaction_id,
            lease_owner,
            lease_generation,
            next_attempt_at_ms,
            error,
            server_failure.unwrap_or(false),
        )
        .await?;
    if let DeferOptimisticWriteResultWire::DiscardedSuperseded {
        replacement_transaction_id,
        result: write_result,
    } = &result
    {
        emit_ops_affected(
            &app,
            &write_result.affected_ops,
            write_result.field_changes.as_ref(),
            None,
        );
        if write_result.revision_advanced {
            emit_cache_changed(&app, &write_result.revision, write_result.reset, None);
        }
        emit_mutation_settled(
            &app,
            settlement_transaction_id,
            write_result.mutation_uuid.clone(),
            "superseded",
            None,
            None,
            Some(replacement_transaction_id.clone()),
        );
    }
    Ok(result)
}

/// Atomically replaces a claimed optimistic layer with the real response.
#[tauri::command]
pub async fn graphql_cache_commit_optimistic_write<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    transaction_id: String,
    lease_owner: String,
    lease_generation: String,
    query: String,
    operation_name: Option<String>,
    variables: Option<Variables>,
    data: serde_json::Value,
) -> Result<CommitOptimisticWriteResultWire, String> {
    let settlement_transaction_id = transaction_id.clone();
    let result = engine_handle(&state)?
        .with_generation(generation)
        .commit_optimistic_write(
            transaction_id,
            lease_owner,
            lease_generation,
            query,
            operation_name,
            variables.unwrap_or_default(),
            data,
        )
        .await?;
    let (write_result, replacement_transaction_id, error) = match &result {
        CommitOptimisticWriteResultWire::Failed {
            result,
            replacement_transaction_id,
            error,
        } => (
            result,
            replacement_transaction_id.clone(),
            Some(error.clone()),
        ),
        CommitOptimisticWriteResultWire::Committed { result } => (result, None, None),
        CommitOptimisticWriteResultWire::CommittedSuperseded {
            replacement_transaction_id,
            result,
        } => (result, Some(replacement_transaction_id.clone()), None),
    };
    emit_ops_affected(
        &app,
        &write_result.affected_ops,
        write_result.field_changes.as_ref(),
        generation_tag(generation).as_deref(),
    );
    if write_result.revision_advanced {
        emit_cache_changed(
            &app,
            &write_result.revision,
            write_result.reset,
            generation_tag(generation).as_deref(),
        );
    }
    emit_mutation_settled(
        &app,
        settlement_transaction_id,
        write_result.mutation_uuid.clone(),
        if replacement_transaction_id.is_some() {
            "superseded"
        } else if error.is_some() {
            "permanently-failed"
        } else {
            "committed"
        },
        error,
        None,
        replacement_transaction_id,
    );
    Ok(result)
}

/// Permanently fails a claimed mutation and drops its optimistic layer.
#[tauri::command]
pub async fn graphql_cache_rollback_optimistic_write<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    transaction_id: String,
    lease_owner: String,
    lease_generation: String,
    error: String,
    error_code: Option<String>,
) -> Result<RollbackOptimisticWriteResultWire, String> {
    let settlement_transaction_id = transaction_id.clone();
    let result = engine_handle(&state)?
        .rollback_optimistic_write(transaction_id, lease_owner, lease_generation)
        .await?;
    match &result {
        RollbackOptimisticWriteResultWire::RolledBack {
            result: write_result,
        } => {
            emit_ops_affected(
                &app,
                &write_result.affected_ops,
                write_result.field_changes.as_ref(),
                None,
            );
            if write_result.revision_advanced {
                emit_cache_changed(&app, &write_result.revision, write_result.reset, None);
            }
            emit_mutation_settled(
                &app,
                settlement_transaction_id,
                write_result.mutation_uuid.clone(),
                "permanently-failed",
                Some(error),
                error_code,
                None,
            );
        }
        RollbackOptimisticWriteResultWire::DiscardedSuperseded {
            replacement_transaction_id,
            result: write_result,
        } => {
            emit_ops_affected(
                &app,
                &write_result.affected_ops,
                write_result.field_changes.as_ref(),
                None,
            );
            if write_result.revision_advanced {
                emit_cache_changed(&app, &write_result.revision, write_result.reset, None);
            }
            emit_mutation_settled(
                &app,
                settlement_transaction_id,
                write_result.mutation_uuid.clone(),
                "superseded",
                None,
                None,
                Some(replacement_transaction_id.clone()),
            );
        }
    }
    Ok(result)
}

/// External invalidation (e.g. websocket push): evicts records and returns
/// (and broadcasts) the affected registered operation ids.
#[tauri::command]
pub async fn graphql_cache_invalidate<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    keys: Vec<String>,
) -> Result<AffectedOperationsResultWire, String> {
    let affected = engine_handle(&state)?
        .with_generation(generation)
        .invalidate(keys)
        .await?;
    emit_ops_affected(
        &app,
        &affected.affected_ops,
        None,
        generation_tag(generation).as_deref(),
    );
    emit_cache_changed(
        &app,
        &affected.revision,
        false,
        generation_tag(generation).as_deref(),
    );
    Ok(affected)
}

/// Deletes stale durable records after a server mutation returns only entity
/// references and broadcasts the affected registered operations.
#[tauri::command]
pub async fn graphql_cache_delete_records<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    generation: Option<uuid::Uuid>,
    keys: Vec<String>,
) -> Result<AffectedOperationsResultWire, String> {
    let affected = engine_handle(&state)?
        .with_generation(generation)
        .delete_records(keys)
        .await?;
    emit_ops_affected(
        &app,
        &affected.affected_ops,
        None,
        generation_tag(generation).as_deref(),
    );
    emit_cache_changed(
        &app,
        &affected.revision,
        false,
        generation_tag(generation).as_deref(),
    );
    Ok(affected)
}

/// Unregisters an operation (urql teardown).
#[tauri::command]
pub async fn graphql_cache_teardown(
    state: State<'_, CacheState>,
    op_id: String,
) -> Result<(), String> {
    engine_handle(&state)?.teardown(op_id).await
}

/// Unregisters every operation owned by a departing document's `client_id`.
///
/// No-op returning `0` when the cache has not been initialized yet so
/// best-effort pagehide/dispose cleanup never fails noisily.
#[tauri::command]
pub async fn graphql_cache_teardown_client(
    state: State<'_, CacheState>,
    client_id: String,
) -> Result<usize, String> {
    let handle = {
        let mut guard = state
            .cache
            .lock()
            .map_err(|_| "graphql cache state poisoned".to_string())?;
        // Record retirement even before `InitializedCache` exists so a cold-start
        // init that completes after teardown cannot register this disposed client.
        guard.mark_client_retired(&client_id);
        let Some(cache) = guard.initialized.as_mut() else {
            return Ok(0);
        };
        for clients in cache.webview_clients.values_mut() {
            clients.remove(&client_id);
        }
        cache
            .webview_clients
            .retain(|_, clients| !clients.is_empty());
        cache.handle.clone()
    };
    Ok(handle.teardown_client(&client_id).await)
}

/// Wipes all cached state (logout). Stops a streamed sync run first: its saved
/// state goes with the database, and its pages belong to the old session.
#[tauri::command]
pub async fn graphql_cache_clear<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
) -> Result<String, String> {
    let handle = engine_handle(&state)?;
    state.sync.stop().await;
    let revision = handle.clear().await?.to_string();
    emit_cache_changed(&app, &revision, true, None);
    Ok(revision)
}

/// Reads durable queue entries without claiming or modifying them.
#[tauri::command]
pub async fn graphql_cache_inspect_mutations(
    state: State<'_, CacheState>,
) -> Result<Vec<cache_core::queue::MutationInspection>, String> {
    engine_handle(&state)?.inspect_mutations().await
}

fn generation_tag(generation: Option<uuid::Uuid>) -> Option<String> {
    generation.map(|value| value.to_string())
}

/// Runs one streamed cache sync and resolves when it ends. The plugin opens
/// the stream with the app's session and writes every frame itself, notifying
/// webviews like the matching ordinary command. Run failures resolve as
/// `ok: false` outcomes; a second run while one is in progress is `busy`.
#[tauri::command]
pub async fn graphql_cache_sync_start<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, CacheState>,
    args: SyncStartArgs,
    traceparent: Option<String>,
) -> Result<SyncRunOutcome, String> {
    let engine = engine_handle(&state)?.downgrade();
    let upstream_trace_id = upstream_trace_id(traceparent.as_deref()).map(str::to_owned);
    Ok(state
        .sync
        .start(
            engine,
            args,
            move |publication| emit_sync_publication(&app, publication),
            upstream_trace_id,
        )
        .await)
}

/// Stops the streamed sync run, if any, and resolves once it has stopped.
/// Pages already written are kept; the next run resumes from them.
#[tauri::command]
pub async fn graphql_cache_sync_stop(state: State<'_, CacheState>) -> Result<(), String> {
    state.sync.stop().await;
    Ok(())
}

/// Keeps a streamed sync run begun before now from writing these records
/// back: the app changed them outside the cache's writes (an edit made
/// through REST). Does nothing when no run is in progress.
#[tauri::command]
pub async fn graphql_cache_sync_fence(
    state: State<'_, CacheState>,
    keys: Vec<String>,
) -> Result<(), String> {
    engine_handle(&state)?.sync_fence(keys).await;
    Ok(())
}

/// Saved state of every streamed sync lane that has run against this
/// database, for the app's sync debug view. Only reads, between a run's
/// frames (`EngineHandle::sync_lane_states`).
#[tauri::command]
pub async fn graphql_cache_sync_lanes(
    state: State<'_, CacheState>,
) -> Result<Vec<SyncLaneState>, String> {
    engine_handle(&state)?.sync_lane_states().await
}
