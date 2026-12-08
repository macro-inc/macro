//! Native transport glue for the same Soup adapter used by cache-wasm.
//! Application policy stays in soup-filter-cache-adapter; commands hold the
//! engine lock across projection preparation and the atomic cache write.

use super::{Engine, TursoStorage, Variables};
use cache_core::predicate::{PredicateQueryResult, ProjectionMutation};
use predicate_index::OptimisticProjectionMutation;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use soup_filter_cache_adapter::{
    SoupFilterCompileOutcome, WritePassStep, WritePasses, WriteResponse,
    authoritative_projection_mutations, compile_current_filter_request as compile_filter_request,
    dirty_projection_mutations, mail, notification_deletion_updates,
    notification_projection_updates, optimistic_notification_updates,
    optimistic_projection_mutations,
};

/// Same request shape as the browser host's `EntityFilterCacheArgs`.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct EntityFilterRequest {
    /// Optional engine-owned row projection and delta cursor.
    pub live_query: Option<soup_filter_cache_adapter::live_query::LiveQueryRequest>,
    /// GraphQL Soup filter AST; policy/validation belongs to the Soup adapter.
    pub filters: Value,
    /// Requested Soup sort method.
    pub sort_method: String,
    /// Requested sort direction.
    pub sort_direction: String,
    /// Bounded maximum page size, validated by the shared compiler.
    pub limit: u16,
    /// Same-query server membership evidence, when reconciliation is requested.
    pub baseline: Option<Vec<PredicateBaselineEntry>>,
    /// Independent local Mail page request, never a server cursor.
    pub mail: Option<mail::PageRequest>,
    /// Orders a `PROPERTY` sort by this property; absent for timestamp sorts.
    /// Only `graphql_cache_entity_filter_property_sort` callers send it.
    #[serde(default)]
    pub property_sort: Option<soup_filter_cache_adapter::property_sort::PropertySort>,
}

/// Server membership evidence supplied by the caller for this exact query.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PredicateBaselineEntry {
    /// Normalized entity key.
    pub key: String,
    /// RFC 3339 timestamp retaining sub-millisecond sort precision; for a
    /// property sort, the row's update time.
    pub sort_timestamp: String,
    /// A property sort's key for the row; absent when it has none.
    #[serde(default)]
    pub sort_primary: Option<i64>,
}

impl PredicateBaselineEntry {
    fn into_entry(
        self,
        property_sort: bool,
        sort_direction: &str,
    ) -> Result<cache_core::predicate::reconciliation::PredicateBaselineEntry, String> {
        if property_sort {
            return soup_filter_cache_adapter::property_sort::property_sort_baseline_entry(
                self.key,
                self.sort_primary,
                &self.sort_timestamp,
                sort_direction,
            )
            .map_err(|error| error.to_string());
        }
        soup_filter_cache_adapter::reconciliation_baseline_entry(self.key, &self.sort_timestamp)
            .map_err(|error| error.to_string())
    }
}

/// Native/browser-compatible filter result. Mail uses the shared adapter's
/// wire representation directly rather than redefining its cursor contract.
#[derive(Serialize)]
#[serde(untagged)]
pub enum EntityFilterResult {
    /// Maintained record deltas for a live query subscription.
    Live(LiveQueryResult),
    /// Canonical cached Mail pagination result.
    Mail(mail::PageResult),
    /// Generic Soup predicate-index result.
    Predicate(PredicateFilterResult),
}

/// Tagged live-view response shared with the browser host.
#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum LiveQueryResult {
    /// Coherent ordered membership and changed selected records.
    LiveQuery {
        /// Core-maintained view delta.
        #[serde(flatten)]
        update: cache_core::engine::live_query::LiveQueryUpdate,
        /// How a property-sorted query was answered
        /// (`TursoStorage::take_sort_plan`).
        #[serde(rename = "sortPlan", skip_serializing_if = "Option::is_none")]
        sort_plan: Option<&'static str>,
    },
}

/// Generic Soup results matching the browser shell's tagged wire contract.
#[derive(Serialize)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
pub enum PredicateFilterResult {
    /// Local results reconciled with same-query server membership evidence.
    Reconciled {
        /// Effective-view revision.
        revision: String,
        /// Matching normalized entity keys in display order.
        keys: Vec<String>,
        /// Survivors backed only by the supplied server baseline.
        retained_keys: Vec<String>,
        /// Whether queued optimistic work contributed to the result.
        optimistic: bool,
        /// How a property-sorted query was answered.
        #[serde(skip_serializing_if = "Option::is_none")]
        sort_plan: Option<&'static str>,
    },
    /// Exact local evaluation over the supported profile.
    Complete {
        /// Effective-view revision.
        revision: String,
        /// Matching normalized entity keys in display order.
        keys: Vec<String>,
        /// Whether queued optimistic work contributed to the result.
        optimistic: bool,
        /// How a property-sorted query was answered.
        #[serde(skip_serializing_if = "Option::is_none")]
        sort_plan: Option<&'static str>,
    },
    /// The requested predicate is outside the local support profile.
    Unsupported,
    /// Required cached proof is missing or uncertain, not a negative match.
    Incomplete {
        /// Effective-view revision.
        revision: String,
    },
}

pub(super) async fn filter(
    engine: &mut Engine<TursoStorage>,
    selections: &mut cache_core::record_selection::cache::RecordSelectionCache,
    generation: &str,
    request: EntityFilterRequest,
) -> Result<EntityFilterResult, String> {
    if let Some(live) = &request.live_query {
        if live.release {
            engine.release_live_query(&live.id);
            return Ok(EntityFilterResult::Predicate(
                PredicateFilterResult::Unsupported,
            ));
        }
        if request.mail.is_some() || request.baseline.is_none() {
            return Err(
                "live queries require a reconciled baseline and do not accept mail cursors".into(),
            );
        }
    }
    if request.property_sort.is_some() && request.mail.is_some() {
        return Err("a property sort cannot page cached Mail".to_owned());
    }
    if let Some(mail_request) = request.mail {
        let baseline = request
            .baseline
            .unwrap_or_default()
            .into_iter()
            .map(|entry| {
                soup_filter_cache_adapter::reconciliation_baseline_entry(
                    entry.key,
                    &entry.sort_timestamp,
                )
            })
            .collect::<Result<Vec<_>, _>>()
            .map_err(|error| error.to_string())?;
        return mail::page_current(
            engine,
            generation,
            request.filters,
            &request.sort_method,
            &request.sort_direction,
            request.limit,
            mail_request,
            &baseline,
        )
        .await
        .map(EntityFilterResult::Mail)
        .map_err(|error| error.to_string());
    }
    let outcome = match &request.property_sort {
        Some(sort) => {
            if request.sort_method != "PROPERTY" {
                return Err("a property sort needs the PROPERTY sort method".to_owned());
            }
            soup_filter_cache_adapter::property_sort::compile_current_property_sort_request(
                engine.storage(),
                request.filters,
                &request.sort_direction,
                request.limit,
                sort,
            )
        }
        None => compile_filter_request(
            request.filters,
            &request.sort_method,
            &request.sort_direction,
            request.limit,
        ),
    }
    .map_err(|error| error.to_string())?;
    // A date sort is ordered here only once every matching document has
    // current date facts; otherwise the server orders it. One that reads the
    // sort index checks that in one probe while every task's facts are
    // current.
    // A plan a request that read nothing left behind is not this one's.
    engine.storage().take_sort_plan();
    let index_ready =
        match request.property_sort.as_ref().and_then(
            soup_filter_cache_adapter::property_sort::PropertySort::indexed_date_definition,
        ) {
            Some(definition) => engine
                .storage()
                .sort_index_ready(definition)
                .map_err(|error| error.to_string())?,
            None => false,
        };
    let outcome = match (&request.property_sort, outcome) {
        (Some(_), SoupFilterCompileOutcome::Supported(query)) if index_ready => {
            SoupFilterCompileOutcome::Supported(query)
        }
        (Some(sort), SoupFilterCompileOutcome::Supported(query)) => {
            match soup_filter_cache_adapter::property_sort::property_sort_fence_query(&query, sort)
                .map_err(|error| error.to_string())?
            {
                Some(fence) => {
                    let fenced = engine
                        .reconcile_predicate_index(&fence, &[])
                        .await
                        .map_err(|error| error.to_string())?;
                    if soup_filter_cache_adapter::property_sort::property_sort_fence_clear(
                        &fenced.value,
                    ) {
                        SoupFilterCompileOutcome::Supported(query)
                    } else {
                        SoupFilterCompileOutcome::Unsupported
                    }
                }
                None => SoupFilterCompileOutcome::Supported(query),
            }
        }
        (_, outcome) => outcome,
    };
    let property_sort = request.property_sort.is_some();
    let result = match outcome {
        SoupFilterCompileOutcome::Unsupported => PredicateFilterResult::Unsupported,
        SoupFilterCompileOutcome::Supported(query) if request.baseline.is_some() => {
            let baseline = request.baseline.unwrap();
            if baseline.len() > cache_core::predicate::reconciliation::MAX_RECONCILIATION_BASELINE {
                return Err("reconciliation baseline is too large".to_owned());
            }
            let baseline = baseline
                .into_iter()
                .map(|entry| entry.into_entry(property_sort, &request.sort_direction))
                .collect::<Result<Vec<_>, _>>()?;
            if let Some(live) = request.live_query {
                let selection = selections
                    .get(engine.schema(), live.document, live.fragment_name)
                    .map_err(|error| error.to_string())?;
                let since = live
                    .since
                    .map(|revision| revision.parse::<cache_core::revision::CacheRevision>())
                    .transpose()
                    .map_err(|error| error.to_string())?;
                let row = soup_filter_cache_adapter::channel_list_row::live_row_shape(live.row);
                let update = engine
                    .read_live_query(
                        &live.id,
                        cache_core::engine::live_query::LiveQuerySpec {
                            query,
                            baseline,
                            selection,
                            row,
                        },
                        since,
                    )
                    .await
                    .map_err(|error| error.to_string())?;
                let sort_plan = engine.storage().take_sort_plan().filter(|_| property_sort);
                return Ok(EntityFilterResult::Live(LiveQueryResult::LiveQuery {
                    update,
                    sort_plan,
                }));
            }
            let result = engine
                .reconcile_predicate_index(&query, &baseline)
                .await
                .map_err(|error| error.to_string())?;
            let sort_plan = engine.storage().take_sort_plan().filter(|_| property_sort);
            PredicateFilterResult::Reconciled {
                sort_plan,
                revision: result.revision.to_string(),
                keys: result
                    .value
                    .keys
                    .into_iter()
                    .map(|key| key.as_str().to_owned())
                    .collect(),
                retained_keys: result
                    .value
                    .retained_keys
                    .into_iter()
                    .map(|key| key.as_str().to_owned())
                    .collect(),
                optimistic: result.value.optimistic,
            }
        }
        SoupFilterCompileOutcome::Supported(query) => {
            let result = engine
                .query_predicate_index(&query)
                .await
                .map_err(|error| error.to_string())?;
            let sort_plan = engine.storage().take_sort_plan().filter(|_| property_sort);
            let revision = result.revision.to_string();
            match result.value {
                PredicateQueryResult::Complete(keys) => PredicateFilterResult::Complete {
                    revision,
                    keys: keys
                        .into_iter()
                        .map(|key| key.as_str().to_owned())
                        .collect(),
                    optimistic: false,
                    sort_plan,
                },
                PredicateQueryResult::Optimistic(keys) => PredicateFilterResult::Complete {
                    revision,
                    keys: keys
                        .into_iter()
                        .map(|key| key.as_str().to_owned())
                        .collect(),
                    optimistic: true,
                    sort_plan,
                },
                PredicateQueryResult::Incomplete => PredicateFilterResult::Incomplete { revision },
            }
        }
    };
    Ok(EntityFilterResult::Predicate(result))
}

pub(super) async fn write_projections(
    engine: &mut Engine<TursoStorage>,
    query: &str,
    operation: Option<&str>,
    variables: &Variables,
    data: &Value,
    identity: Option<&str>,
    normalized: Option<&cache_core::normalize::RecordUpdates>,
) -> Result<Vec<ProjectionMutation>, String> {
    let mut passes = write_passes(engine, query, operation, data, identity).await?;
    let schema = engine.schema_snapshot();
    let response = write_response(&schema, query, operation, variables, data, normalized);
    loop {
        if let WritePassStep::Done(projections) = passes
            .step(engine, &response)
            .await
            .map_err(|error| error.to_string())?
        {
            return Ok(projections);
        }
    }
}

/// The projection passes of a write, after the authoritative rows its
/// response sets. Reads storage only for the bound account.
pub(super) async fn write_passes(
    engine: &mut Engine<TursoStorage>,
    query: &str,
    operation: Option<&str>,
    data: &Value,
    identity: Option<&str>,
) -> Result<WritePasses, String> {
    let projections = authoritative_projection_mutations(engine.schema(), query, operation, data)
        .map_err(|error| error.to_string())?;
    // Do not compose the new viewer's partial writes with the old viewer's
    // authoritative data. Engine still owns the actual atomic identity reset.
    let reuse_stored_identity =
        soup_filter_cache_adapter::host_projections::reuses_stored_identity(engine, identity)
            .await
            .map_err(|error| error.to_string())?;
    Ok(WritePasses::new(reuse_stored_identity, projections))
}

/// The response the projection passes read. They share one normalization of
/// it: the engine's, when the caller normalized it for the write.
pub(super) fn write_response<'a>(
    schema: &'a cache_core::meta::Schema,
    query: &'a str,
    operation: Option<&'a str>,
    variables: &'a Variables,
    data: &'a Value,
    normalized: Option<&'a cache_core::normalize::RecordUpdates>,
) -> WriteResponse<'a> {
    match normalized {
        Some(updates) => {
            WriteResponse::with_updates(schema, query, operation, variables, data, updates)
        }
        None => WriteResponse::new(schema, query, operation, variables, data),
    }
}

pub(super) async fn optimistic_projections(
    engine: &Engine<TursoStorage>,
    query: &str,
    operation: Option<&str>,
    variables: &Variables,
    data: &Value,
    created_at_ms: i64,
) -> Result<Vec<OptimisticProjectionMutation>, String> {
    let mut projections = optimistic_projection_mutations(data, created_at_ms);
    projections.extend(
        optimistic_notification_updates(
            notification_projection_updates(
                engine.schema(),
                engine.storage(),
                query,
                operation,
                variables,
                data,
            )
            .await
            .map_err(|error| error.to_string())?,
        )
        .map_err(|error| error.to_string())?,
    );
    projections.extend(mail::optimistic_updates(
        mail::projection_updates(
            engine.schema(),
            engine.storage(),
            query,
            operation,
            variables,
            data,
        )
        .await
        .map_err(|error| error.to_string())?,
    ));
    projections.extend(
        mail::draft_optimistic_updates(
            engine.schema(),
            engine.storage(),
            query,
            operation,
            variables,
            data,
        )
        .await
        .map_err(|error| error.to_string())?,
    );
    soup_filter_cache_adapter::properties::augment_optimistic(
        engine.schema(),
        engine.storage(),
        query,
        operation,
        variables,
        data,
        projections,
    )
    .await
    .map_err(|error| error.to_string())
}

pub(super) async fn invalidation_projections(
    engine: &Engine<TursoStorage>,
    keys: &[String],
) -> Result<Vec<ProjectionMutation>, String> {
    let mut projections = dirty_projection_mutations(keys);
    projections.extend(mail::dirty_updates(keys));
    projections.extend(
        notification_deletion_updates(engine.storage(), keys, true)
            .await
            .map_err(|error| error.to_string())?,
    );
    projections.extend(
        soup_filter_cache_adapter::properties::deletion_updates(engine.storage(), keys)
            .await
            .map_err(|error| error.to_string())?,
    );
    Ok(soup_filter_cache_adapter::properties::current_mutations(
        projections,
    ))
}

pub(super) async fn deletion_projections(
    engine: &Engine<TursoStorage>,
    keys: &[String],
) -> Result<Vec<ProjectionMutation>, String> {
    soup_filter_cache_adapter::host_projections::deletion_projections(engine, keys)
        .await
        .map_err(|error| error.to_string())
}
