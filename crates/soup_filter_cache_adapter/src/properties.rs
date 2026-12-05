//! Property-aware host projections. Legacy capsule/notification composition is
//! reused, then upgraded with explicit property snapshots in the same write.
//! No database schema or queued-mutation format change is required.

use super::{SoupFilterCacheAdapterError, WriteResponse};
use crate::mail::ProjectionError;
use cache_core::predicate::{
    ProjectionMutation, ProjectionState, apply_authoritative_projection_mutations,
};
use cache_core::store::DurableRead;
use item_filter_index::{properties as facts, vocabulary};
use predicate_index::{
    ExactFact, IndexDocument, OptimisticProjectionMutation, Profile, RecordKey, Token,
};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};

mod optimistic;
mod prepare;
pub(crate) use prepare::{PARENT_INPUTS, PARENTS, PROPERTY_INPUTS};
#[cfg(all(test, not(target_arch = "wasm32")))]
mod test;

pub use optimistic::augment_optimistic;
use prepare::prepare;

fn error(error: impl std::fmt::Display) -> SoupFilterCacheAdapterError {
    SoupFilterCacheAdapterError(error.to_string())
}

fn current_profile(profile: &Profile) -> Profile {
    if profile == &vocabulary::profile_v4() || profile == &vocabulary::profile_v6() {
        vocabulary::profile_v7()
    } else if profile == &item_filter_index::mail::profile() {
        facts::mail_profile()
    } else {
        profile.clone()
    }
}

fn legacy_profile(profile: &Profile) -> Profile {
    if profile == &vocabulary::profile_v7() || profile == &vocabulary::profile_v6() {
        vocabulary::profile_v4()
    } else if profile == &facts::mail_profile() {
        item_filter_index::mail::profile()
    } else {
        profile.clone()
    }
}

fn is_current(profile: &Profile) -> bool {
    profile == &vocabulary::profile_v7() || profile == &facts::mail_profile()
}

fn is_extension_attribute(attribute: &Token) -> bool {
    facts::is_property_attribute(attribute) || attribute.as_str() == "is-favorited"
}

fn property_facts(state: Option<&ProjectionState>) -> Option<Vec<ExactFact>> {
    let ProjectionState::Complete(document) = state? else {
        return None;
    };
    is_current(&document.profile).then(|| {
        document
            .exact_facts
            .iter()
            .filter(|fact| is_extension_attribute(&fact.attribute))
            .cloned()
            .collect()
    })
}

fn is_task_document(document: &IndexDocument) -> bool {
    document.partition == vocabulary::document_partition()
        && document.exact_facts.iter().any(|fact| {
            fact.attribute == vocabulary::document_sub_type() && fact.value.as_bytes() == b"task"
        })
}

// Check cardinality before canonicalization: repeated IDs are ambiguous too.
fn normalize_task_status_properties(properties: &mut Vec<ExactFact>) {
    let status = facts::select_attribute(item_filter_index::STATUS_PROPERTY_DEFINITION_ID);
    if properties
        .iter()
        .filter(|fact| fact.attribute == status)
        .count()
        != 1
    {
        properties.retain(|fact| fact.attribute != status);
    }
}

fn legacy_state(mut state: ProjectionState) -> ProjectionState {
    match &mut state {
        ProjectionState::Complete(document) => {
            document.profile = legacy_profile(&document.profile);
            document
                .exact_facts
                .retain(|fact| !is_extension_attribute(&fact.attribute));
        }
        ProjectionState::Incomplete { profile, .. } => *profile = legacy_profile(profile),
    }
    state
}

fn incomplete(key: RecordKey, profile: Profile, partition: Token) -> ProjectionMutation {
    ProjectionMutation::MarkIncomplete {
        record_key: key,
        profile,
        partition,
        kind: cache_core::predicate::ProjectionIncompleteKind::Missing,
    }
}

fn extend_document(
    mut document: IndexDocument,
    properties: Option<Vec<ExactFact>>,
    status_refreshed: bool,
) -> ProjectionMutation {
    document.profile = current_profile(&document.profile);
    if document.partition == item_filter_index::calls::partition() {
        return ProjectionMutation::Replace(document);
    }
    if crate::crm::is_partition(&document.partition)
        || document.partition == item_filter_index::agent_sessions::partition()
    {
        // CRM lists and session legs compile without property or favorite
        // filters, so their documents are complete without that evidence.
        return ProjectionMutation::Replace(document);
    }
    let Some(mut properties) = properties.filter(|facts| {
        facts
            .iter()
            .any(|fact| fact.attribute.as_str() == "is-favorited")
    }) else {
        return incomplete(document.record_key, document.profile, document.partition);
    };
    if is_task_document(&document) {
        normalize_task_status_properties(&mut properties);
        let status = facts::select_attribute(item_filter_index::STATUS_PROPERTY_DEFINITION_ID);
        let from_properties = properties
            .iter()
            .filter(|fact| fact.attribute == status)
            .map(|fact| &fact.value)
            .collect::<Vec<_>>();
        let from_capsule = document
            .exact_facts
            .iter()
            .filter(|fact| fact.attribute == vocabulary::task_status_option())
            .map(|fact| &fact.value)
            .collect::<Vec<_>>();
        // A new server capsule cannot establish the raw property's cardinality.
        // Contradicted cached values need a fresh authoritative property snapshot.
        if !status_refreshed && from_properties != from_capsule {
            return incomplete(document.record_key, document.profile, document.partition);
        }
        document
            .exact_facts
            .retain(|fact| fact.attribute != vocabulary::task_status_option());
        document.exact_facts.extend(
            properties
                .iter()
                .filter(|fact| fact.attribute == status)
                .map(|fact| ExactFact {
                    attribute: vocabulary::task_status_option(),
                    value: fact.value.clone(),
                }),
        );
    }
    document.exact_facts.extend(properties);
    document.canonicalize();
    if document.validate().is_err() {
        return incomplete(document.record_key, document.profile, document.partition);
    }
    ProjectionMutation::Replace(document)
}

/// Upgrade legacy core/Mail mutations and maintain property-only writes atomically.
/// An absent property snapshot cannot establish completeness; it may only retain
/// same-identity property proof already present in the current profile.
#[expect(
    clippy::too_many_arguments,
    reason = "explicit schema, storage, and authoritative write context"
)]
pub async fn augment_authoritative<S: cache_core::predicate::PredicateIndexStorage>(
    schema: &cache_core::meta::Schema,
    storage: &S,
    query: &str,
    operation: Option<&str>,
    variables: &Map<String, Value>,
    data: &Value,
    reuse_stored_identity: bool,
    mutations: Vec<ProjectionMutation>,
) -> Result<Vec<ProjectionMutation>, ProjectionError<S::Error>> {
    let response = WriteResponse::new(schema, query, operation, variables, data);
    augment_authoritative_response(storage, &response, reuse_stored_identity, mutations).await
}

/// [`augment_authoritative`] over a response the other passes share.
pub async fn augment_authoritative_response<S: DurableRead>(
    storage: &S,
    response: &WriteResponse<'_>,
    reuse_stored_identity: bool,
    mutations: Vec<ProjectionMutation>,
) -> Result<Vec<ProjectionMutation>, ProjectionError<S::Error>> {
    let (operation, variables, data) =
        (response.operation(), response.variables(), response.data());
    let changes = prepare(storage, response, reuse_stored_identity).await?;
    let mut by_key: BTreeMap<RecordKey, Vec<ProjectionMutation>> = BTreeMap::new();
    for mutation in mutations {
        by_key
            .entry(mutation.record_key().clone())
            .or_default()
            .push(mutation);
    }
    for key in changes.keys() {
        by_key.entry(key.clone()).or_default();
    }
    let keys: Vec<_> = by_key.keys().cloned().collect();
    let bases = if reuse_stored_identity {
        storage
            .read_projection_states(&keys)
            .await
            .map_err(ProjectionError::Storage)?
    } else {
        vec![None; keys.len()]
    };
    let mut result = Vec::new();
    for ((key, mutations), base) in by_key.into_iter().zip(bases) {
        let properties = changes.get(&key).map_or_else(
            || property_facts(base.as_ref()),
            |change| change.apply(property_facts(base.as_ref())),
        );
        // Apply legacy core patches in scratch state only. Their field masks and
        // server-owned facts remain authoritative; property proof is kept apart.
        let mut states: HashMap<_, _> = base
            .map(|base| (key.clone(), legacy_state(base)))
            .into_iter()
            .collect();
        apply_authoritative_projection_mutations(&mut states, &mutations);
        if let Some(state) = states.remove(&key) {
            result.push(match state {
                ProjectionState::Complete(document) => extend_document(
                    document,
                    properties,
                    changes
                        .get(&key)
                        .is_some_and(prepare::Changes::refreshes_task_status),
                ),
                ProjectionState::Incomplete {
                    record_key,
                    profile,
                    partition,
                    kind,
                } => ProjectionMutation::MarkIncomplete {
                    record_key,
                    profile: current_profile(&profile),
                    partition,
                    kind,
                },
            });
        } else if mutations
            .iter()
            .any(|mutation| matches!(mutation, ProjectionMutation::Delete(_)))
        {
            result.push(ProjectionMutation::Delete(key));
        }
    }
    if crate::backfill_requirements(operation).complete_properties
        && result
            .iter()
            .any(|mutation| matches!(mutation, ProjectionMutation::MarkIncomplete { .. }))
    {
        return Err(error("Soup backfill contains an incomplete property projection").into());
    }
    if reuse_stored_identity && operation == Some("Soup") {
        result.extend(crate::calls::first_page_updates(storage, variables, data, &result).await?);
        result.extend(crate::agent_sessions::first_page_updates(storage, variables, data).await?);
        result.extend(
            crate::mail::reconciliation::first_page_updates(storage, variables, data, &result)
                .await?,
        );
    }
    // Quick Access reads its companies with the preview page.
    if reuse_stored_identity && matches!(operation, Some("Soup" | "SoupPreviewPage")) {
        result.extend(crate::crm::first_page_updates(storage, variables, data, &result).await?);
    }
    Ok(result)
}

/// Convert versioned invalidation/member-edit messages to the current profiles.
/// Used for direct deletion/invalidation paths which do not carry a GraphQL write.
pub fn current_mutations(mutations: Vec<ProjectionMutation>) -> Vec<ProjectionMutation> {
    mutations
        .into_iter()
        .map(|mut mutation| {
            match &mut mutation {
                ProjectionMutation::Replace(document) => {
                    if !is_current(&document.profile) {
                        return incomplete(
                            document.record_key.clone(),
                            current_profile(&document.profile),
                            document.partition.clone(),
                        );
                    }
                    document.profile = current_profile(&document.profile)
                }
                ProjectionMutation::Patch { profile, .. }
                | ProjectionMutation::PatchExact { profile, .. }
                | ProjectionMutation::MarkIncomplete { profile, .. } => {
                    *profile = current_profile(profile)
                }
                ProjectionMutation::Delete(_) => {}
            }
            mutation
        })
        .collect()
}

/// Invalidate parent property evidence before a normalized property row is removed.
pub async fn deletion_updates<S: cache_core::predicate::PredicateIndexStorage>(
    storage: &S,
    keys: &[String],
) -> Result<Vec<ProjectionMutation>, ProjectionError<S::Error>> {
    prepare::deletion_updates(storage, keys).await
}
