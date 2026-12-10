//! What a viewer's CRM permission change does to the application cache.
//!
//! Browser and native owners call this under their engine lock. A proven
//! denial, or losing the team scope the cache was filled under, empties the
//! cache as an account change does, in the storage transaction that records
//! the new policy ([`Engine::transition_authority`]): the content comes back
//! from the server under the access the person holds now. What they authored
//! stays: queued mutations are still sent, without their copied responses,
//! and the email draft journal is the frontend's. Initial non-denied proofs
//! and same-team regrants keep everything.

use cache_core::engine::authority::AuthorityTransition;
use cache_core::engine::{Engine, EngineError};
use cache_core::queue::OptimisticSource;
use cache_core::store::Storage;
use serde_json::{Map, Value};
use uuid::Uuid;

#[cfg(all(test, not(target_arch = "wasm32")))]
mod measurement;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod test;

/// Retain only authored legacy draft recovery fields before removing copied
/// email responses. This metadata is consumed by the existing draft migration;
/// it is never used to render or authorize a thread.
pub fn preserve_legacy_draft(source: &mut OptimisticSource, operation: Option<&str>) {
    source.client_metadata = legacy_draft_metadata(
        source.client_metadata.take(),
        &source.mutation_data,
        operation,
    );
}

/// Inspect replayable command intent without returning copied response snapshots.
/// This path stays available when permission proofs cannot be fetched offline.
pub async fn inspect_authored_mutations<S: Storage>(
    engine: &Engine<S>,
) -> Result<Vec<cache_core::queue::MutationInspection>, EngineError<S::Error>> {
    let mut entries = engine.inspect_mutations().await?;
    for entry in &mut entries {
        entry.client_metadata = legacy_draft_metadata(
            entry.client_metadata.take(),
            &entry.optimistic_data,
            entry.operation_name.as_deref(),
        );
        entry.optimistic_data = Value::Object(Map::new());
    }
    Ok(entries)
}

/// Extract the authored recovery fields before a stale enqueue is sanitized.
pub fn legacy_draft_metadata(
    mut metadata: Option<Value>,
    data: &Value,
    operation: Option<&str>,
) -> Option<Value> {
    if operation != Some("SaveEmailDraft") {
        return metadata;
    }
    let Some(draft) = data
        .get("saveEmailDraft")
        .and_then(|value| value.get("draft"))
    else {
        return metadata;
    };
    let mut recovery = Map::new();
    for field in ["attachmentsDraft", "attachmentsForwarded", "linkId", "from"] {
        if let Some(value) = draft.get(field) {
            recovery.insert(field.into(), value.clone());
        }
    }
    if recovery.is_empty() {
        return metadata;
    }
    let value = metadata.get_or_insert_with(|| Value::Object(Map::new()));
    if let Some(value) = value.as_object_mut() {
        value
            .entry("legacyDraftRecovery")
            .or_insert(Value::Object(recovery));
    }
    metadata
}

/// Finish a cleanup an earlier build began before exposing cached data: its
/// closed marker survived an interruption. This uses the already persisted
/// policy and never requests server permission.
pub async fn resume_crm_retirement<S: Storage>(
    engine: &mut Engine<S>,
) -> Result<Option<AuthorityTransition>, EngineError<S::Error>> {
    let Some(pending) = engine.unfinished_retirement().await? else {
        return Ok(None);
    };
    let Some(policy) = pending.policy else {
        return Ok(None);
    };
    let current = engine.current_authority(&pending.identity).await?;
    transition_crm_authority_with_revision(
        engine,
        &pending.identity,
        current.generation,
        policy,
        pending.visibility_revision,
    )
    .await
    .map(Some)
}

/// Apply one fresh proof against the generation captured before its request.
pub async fn transition_crm_authority<S: Storage>(
    engine: &mut Engine<S>,
    identity: &str,
    expected: Uuid,
    policy: String,
) -> Result<AuthorityTransition, EngineError<S::Error>> {
    transition_crm_authority_with_revision(engine, identity, expected, policy, None).await
}

/// Apply one fresh proof (with optional monotonic team visibility revision)
/// against the generation captured before its request.
#[tracing::instrument(
    name = "crm.access.owner.transition",
    skip_all,
    fields(
        crm.access.denied = policy.ends_with(":denied"),
        crm.access.visibility_revision = ?visibility_revision,
        crm.access.cleared = tracing::field::Empty,
        crm.access.changed = tracing::field::Empty,
    ),
    err
)]
pub async fn transition_crm_authority_with_revision<S: Storage>(
    engine: &mut Engine<S>,
    identity: &str,
    expected: Uuid,
    policy: String,
    visibility_revision: Option<u64>,
) -> Result<AuthorityTransition, EngineError<S::Error>> {
    // Account changes already reset the engine transactionally. Denial, loss of
    // the prior team scope, or a monotonic same-team visibility-loss advance
    // clears copied content the same way; initial non-denied proofs, zero
    // baselines on legacy snapshots, and same-team regrants preserve it.
    let previous = engine.current_authority(identity).await?;
    let previous_team = previous
        .policy
        .as_deref()
        .and_then(|value| value.split_once(':'))
        .map(|(team, _)| team);
    let next_team = policy.split_once(':').map(|(team, _)| team);
    let same_team_allowed = previous_team.is_some()
        && previous_team == next_team
        && previous
            .policy
            .as_deref()
            .is_some_and(|value| value.ends_with(":allowed"))
        && policy.ends_with(":allowed");
    if same_team_allowed
        && let (Some(prev_rev), Some(next_rev)) =
            (previous.visibility_revision, visibility_revision)
        && next_rev < prev_rev
    {
        return Err(EngineError::StaleAuthority);
    }
    let effective_revision = if policy.ends_with(":allowed") {
        visibility_revision.or(if same_team_allowed {
            previous.visibility_revision
        } else {
            None
        })
    } else {
        None
    };
    let visibility_lost = same_team_allowed
        && match (previous.visibility_revision, effective_revision) {
            (Some(prev_rev), Some(next_rev)) => next_rev > prev_rev,
            (None, Some(next_rev)) => previous.ready && next_rev > 0,
            _ => false,
        };
    let clear = policy.ends_with(":denied")
        || previous_team.is_some_and(|team| Some(team) != next_team)
        || visibility_lost;
    // Only a clear advances the revision; a legacy closed marker forces one.
    let revision = engine.current_revision();
    let result = engine
        .transition_authority_with_revision(
            identity,
            expected,
            policy,
            effective_revision,
            clear,
            preserve_legacy_draft,
        )
        .await?;
    let span = tracing::Span::current();
    span.record("crm.access.cleared", result.revision != revision);
    span.record("crm.access.changed", result.changed);
    Ok(result)
}
