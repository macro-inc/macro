//! Generic predicate-projection lifecycle and exact-query storage port.

pub mod reconciliation;

#[cfg(test)]
mod test;

use crate::{
    queue::{MutationId, MutationQueueSnapshot},
    store::Storage,
    value::EntityKey,
};
use maybe_send::MaybeSend;
pub use predicate_index::ProjectionIncompleteKind;
use predicate_index::{
    EffectiveOptimisticProjection, ExactAttributePatch, ExactFact, IndexDocument,
    IntegerAttributePatch, IntegerFact, OptimisticProjectionMutation, OptimisticProjectionState,
    OptimisticUncertainty, PendingOptimisticProjection, Profile, RecordKey, Token,
    ValidatedIndexQuery, ValidationError,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use thiserror::Error;

/// Persisted projection state for one supported normalized record.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectionState {
    /// Complete facts that atomically replace all older facts.
    Complete(IndexDocument),
    /// Non-queryable state retained with enough generic scope metadata to force fallback.
    Incomplete {
        /// Normalized record key.
        record_key: RecordKey,
        /// Profile whose local scope is incomplete.
        profile: Profile,
        /// Partition whose local scope is incomplete.
        partition: Token,
        /// Incompleteness reason.
        kind: ProjectionIncompleteKind,
    },
}

impl ProjectionState {
    /// Read the normalized record key.
    pub fn record_key(&self) -> &RecordKey {
        match self {
            Self::Complete(document) => &document.record_key,
            Self::Incomplete { record_key, .. } => record_key,
        }
    }

    /// Read the profile.
    pub fn profile(&self) -> &Profile {
        match self {
            Self::Complete(document) => &document.profile,
            Self::Incomplete { profile, .. } => profile,
        }
    }

    /// Read the partition.
    pub fn partition(&self) -> &Token {
        match self {
            Self::Complete(document) => &document.partition,
            Self::Incomplete { partition, .. } => partition,
        }
    }
}

/// One active queue layer supplied to deterministic projection composition.
#[derive(Debug, Clone, Copy)]
pub struct ProjectionMutationLayer<'a> {
    /// Durable queue ID and effective owner when this layer touches a key.
    pub owner: u64,
    /// Record-local projection mutations in source order.
    pub mutations: &'a [OptimisticProjectionMutation],
}

/// Deterministic optimistic projection composition failure.
#[derive(Debug, Error)]
pub enum ProjectionCompositionError {
    /// A mutation or composed document violated predicate-index bounds.
    #[error(transparent)]
    Validation(#[from] ValidationError),
    /// Active queue layers were not supplied in strictly increasing order.
    #[error("optimistic projection layers are not in strict queue order")]
    LayerOrder,
    /// A supplied base or effective shadow belonged to another record key.
    #[error("optimistic projection base does not match the requested record key")]
    RecordKeyMismatch,
    /// A staged reconciliation has duplicate keys or an inactive owner.
    #[error("optimistic shadow reconciliation is inconsistent")]
    InvalidReconciliation,
}

/// Owner of a projection shadow staged before storage assigns the new queue id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StagedOptimisticProjectionOwner {
    /// An existing durable mutation remains the final owner.
    Existing(MutationId),
    /// The newly inserted tail mutation is the final owner.
    Enqueued,
}

/// Effective projection shadow staged for a UUID-aware queue upsert.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedOptimisticProjection {
    /// Existing or transaction-local final owner.
    pub owner: StagedOptimisticProjectionOwner,
    /// Effective optimistic state.
    pub state: OptimisticProjectionState,
    /// Attributes whose effective value remains uncertain.
    pub uncertainty: OptimisticUncertainty,
}

/// Atomic optimistic-shadow replacement staged against exact queue lifecycle state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OptimisticUpsertReconciliation {
    /// Exact queue state observed while rebuilding optimistic layers. `None`
    /// is reserved for direct storage callers that do not stage shadows.
    pub expected_queue: Option<Vec<MutationQueueSnapshot>>,
    /// Keys to remove or replace, in deterministic key order.
    pub affected_keys: Vec<RecordKey>,
    /// Effective replacements for keys still touched by proposed layers.
    pub replacements: Vec<StagedOptimisticProjection>,
}

impl OptimisticUpsertReconciliation {
    /// Validates deterministic keys, replacement ownership, and projection bounds.
    pub fn validate(&self) -> Result<(), ProjectionCompositionError> {
        if self.affected_keys.windows(2).any(|keys| keys[0] >= keys[1]) {
            return Err(ProjectionCompositionError::InvalidReconciliation);
        }
        if let Some(queue) = &self.expected_queue
            && (queue.iter().any(|row| row.id == 0)
                || queue.windows(2).any(|rows| rows[0].id >= rows[1].id))
        {
            return Err(ProjectionCompositionError::LayerOrder);
        }
        let existing = self
            .expected_queue
            .iter()
            .flatten()
            .map(|row| row.id)
            .collect::<BTreeSet<_>>();
        let affected = self.affected_keys.iter().collect::<BTreeSet<_>>();
        let mut replacement_keys = BTreeSet::new();
        for replacement in &self.replacements {
            let projection = EffectiveOptimisticProjection {
                owner: match replacement.owner {
                    StagedOptimisticProjectionOwner::Existing(owner) => owner,
                    StagedOptimisticProjectionOwner::Enqueued => u64::MAX,
                },
                state: replacement.state.clone(),
                uncertainty: replacement.uncertainty.clone(),
            };
            projection.validate()?;
            if matches!(
                replacement.owner,
                StagedOptimisticProjectionOwner::Existing(owner) if !existing.contains(&owner)
            ) || !affected.contains(replacement.state.record_key())
                || !replacement_keys.insert(replacement.state.record_key())
            {
                return Err(ProjectionCompositionError::InvalidReconciliation);
            }
        }
        Ok(())
    }
}

/// Atomic shadow replacement staged against one exact durable queue identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OptimisticShadowReconciliation {
    /// Ordered mutation IDs observed while composing replacements.
    pub expected_queue: Vec<u64>,
    /// Keys to remove or replace, in deterministic key order.
    pub affected_keys: Vec<RecordKey>,
    /// Effective replacements for keys still touched by active layers.
    pub replacements: Vec<EffectiveOptimisticProjection>,
}

impl OptimisticShadowReconciliation {
    /// Validate queue order, key uniqueness, replacement ownership, and bounds.
    pub fn validate(&self, settled: u64) -> Result<(), ProjectionCompositionError> {
        if self.expected_queue.first().copied() != Some(settled)
            || self.expected_queue.contains(&0)
            || self
                .expected_queue
                .windows(2)
                .any(|owners| owners[0] >= owners[1])
        {
            return Err(ProjectionCompositionError::LayerOrder);
        }
        if self.affected_keys.windows(2).any(|keys| keys[0] >= keys[1]) {
            return Err(ProjectionCompositionError::InvalidReconciliation);
        }
        let active_owners = self
            .expected_queue
            .iter()
            .copied()
            .skip(1)
            .collect::<BTreeSet<_>>();
        let affected = self.affected_keys.iter().collect::<BTreeSet<_>>();
        let mut replacement_keys = BTreeSet::new();
        for replacement in &self.replacements {
            replacement.validate()?;
            if !active_owners.contains(&replacement.owner)
                || !affected.contains(replacement.state.record_key())
                || !replacement_keys.insert(replacement.state.record_key())
            {
                return Err(ProjectionCompositionError::InvalidReconciliation);
            }
        }
        Ok(())
    }
}

/// Compose one key from authority and all active queue layers.
///
/// `None` means no active optimistic mutation touches the key and therefore no
/// shadow should be persisted. Layers must be supplied in ascending queue order.
pub fn compose_effective_optimistic_projection(
    record_key: &RecordKey,
    authoritative: Option<&ProjectionState>,
    layers: &[ProjectionMutationLayer<'_>],
) -> Result<Option<EffectiveOptimisticProjection>, ProjectionCompositionError> {
    let (mut state, mut uncertainty) = initial_composition(record_key, authoritative, None)?;
    let mut previous_owner = None;
    let mut owner = None;
    for layer in layers {
        if layer.owner == 0 || previous_owner.is_some_and(|previous| previous >= layer.owner) {
            return Err(ProjectionCompositionError::LayerOrder);
        }
        previous_owner = Some(layer.owner);
        for mutation in layer
            .mutations
            .iter()
            .filter(|mutation| mutation.record_key() == record_key)
        {
            mutation.validate()?;
            apply_projection_mutation(&mut state, &mut uncertainty, mutation)?;
            owner = Some(layer.owner);
        }
    }
    let Some(owner) = owner else {
        return Ok(None);
    };
    settle(&mut state);
    derive_uncertainty(state.as_ref(), &mut uncertainty);
    let projection = EffectiveOptimisticProjection {
        owner,
        state: state.expect("an applied mutation always produces effective state"),
        uncertainty,
    };
    projection.validate()?;
    Ok(Some(projection))
}

/// Compose one key from authority and each prefix of the active queue layers
/// that ends with a layer touching it, in queue order, as
/// [`compose_effective_optimistic_projection`] composes the whole queue, and
/// pass each to `keep`. Each prefix is checked as a whole, so a layer past the
/// attribute limit that a later layer undoes leaves only its own prefix
/// incomplete. Returns the last prefix, the whole queue's composition, when
/// `keep` keeps every one; `None` when no layer touches the key or at the
/// first prefix `keep` rejects, composing no further. Layers must be supplied
/// in ascending queue order.
pub fn compose_effective_optimistic_prefixes(
    record_key: &RecordKey,
    authoritative: Option<&ProjectionState>,
    layers: &[ProjectionMutationLayer<'_>],
    mut keep: impl FnMut(&EffectiveOptimisticProjection) -> bool,
) -> Result<Option<EffectiveOptimisticProjection>, ProjectionCompositionError> {
    let (mut state, mut uncertainty) = initial_composition(record_key, authoritative, None)?;
    let mut previous_owner = None;
    let mut last = None;
    for layer in layers {
        if layer.owner == 0 || previous_owner.is_some_and(|previous| previous >= layer.owner) {
            return Err(ProjectionCompositionError::LayerOrder);
        }
        previous_owner = Some(layer.owner);
        let mut touched = false;
        for mutation in layer
            .mutations
            .iter()
            .filter(|mutation| mutation.record_key() == record_key)
        {
            mutation.validate()?;
            apply_projection_mutation(&mut state, &mut uncertainty, mutation)?;
            touched = true;
        }
        if !touched {
            continue;
        }
        let mut settled = state.clone();
        settle(&mut settled);
        // An applied mutation always leaves a state.
        let Some(settled) = settled else {
            continue;
        };
        let mut derived = uncertainty.clone();
        derive_uncertainty(Some(&settled), &mut derived);
        let projection = EffectiveOptimisticProjection {
            owner: layer.owner,
            state: settled,
            uncertainty: derived,
        };
        projection.validate()?;
        if !keep(&projection) {
            return Ok(None);
        }
        last = Some(projection);
    }
    Ok(last)
}

/// Apply one newly enqueued layer to the current effective shadow or authority.
///
/// The returned value has no owner because storage binds it to the mutation ID
/// assigned in the same enqueue transaction.
pub fn compose_pending_optimistic_projection(
    record_key: &RecordKey,
    authoritative: Option<&ProjectionState>,
    current: Option<&EffectiveOptimisticProjection>,
    mutations: &[OptimisticProjectionMutation],
) -> Result<Option<PendingOptimisticProjection>, ProjectionCompositionError> {
    let (mut state, mut uncertainty) = initial_composition(record_key, authoritative, current)?;
    let mut touched = false;
    for mutation in mutations
        .iter()
        .filter(|mutation| mutation.record_key() == record_key)
    {
        mutation.validate()?;
        apply_projection_mutation(&mut state, &mut uncertainty, mutation)?;
        touched = true;
    }
    if !touched {
        return Ok(None);
    }
    settle(&mut state);
    derive_uncertainty(state.as_ref(), &mut uncertainty);
    let projection = PendingOptimisticProjection {
        state: state.expect("an applied mutation always produces effective state"),
        uncertainty,
    };
    projection.validate()?;
    Ok(Some(projection))
}

/// Recompute every derived sort fact (`SORT_FACT_DERIVATIONS`) from the
/// document's other facts. A stored mutation written by an older build, or
/// a patch whose copy was taken before its source changed, never decides a
/// derived value. Returns whether any derived fact changed.
fn derive_sort_facts(document: &mut IndexDocument) -> bool {
    let mut changed = false;
    for derivation in item_filter_index::SORT_FACT_DERIVATIONS {
        changed |= derivation.apply(document);
    }
    changed |= item_filter_index::properties::derive_sort_index(document);
    changed
}

/// What an authoritative document that fails validation becomes. Past the
/// attribute limit (a derived fact can take it there) it is `Missing`, like a
/// projection past the limit, so retained server rows stay: an authoritative
/// `Dirty` without a shadow revokes them.
fn invalid_kind(error: &ValidationError) -> ProjectionIncompleteKind {
    match error {
        ValidationError::DocumentAttributes => ProjectionIncompleteKind::Missing,
        _ => ProjectionIncompleteKind::Dirty,
    }
}

/// Makes a composed shadow that does not fit the predicate-index bounds
/// incomplete (`Dirty`; reads treat every incomplete shadow alike). Only the
/// final document is checked, so a step past the limit that a later step
/// undoes (an unarchive, then an archive) keeps it.
fn settle(state: &mut Option<OptimisticProjectionState>) {
    let Some(OptimisticProjectionState::Complete(document)) = state else {
        return;
    };
    if document.validate().is_ok() {
        return;
    }
    let incomplete = OptimisticProjectionState::Incomplete {
        record_key: document.record_key.clone(),
        profile: document.profile.clone(),
        partition: document.partition.clone(),
        kind: ProjectionIncompleteKind::Dirty,
    };
    *state = Some(incomplete);
}

/// Derived facts are exactly as uncertain as the facts they come from.
fn derive_uncertainty(
    state: Option<&OptimisticProjectionState>,
    uncertainty: &mut OptimisticUncertainty,
) {
    let Some(state) = state else {
        return;
    };
    for derivation in item_filter_index::SORT_FACT_DERIVATIONS {
        derivation.apply_uncertainty(state.profile(), uncertainty);
    }
    if let OptimisticProjectionState::Complete(document) = state {
        item_filter_index::properties::sort_index_uncertainty(document, uncertainty);
    }
}

fn initial_composition(
    record_key: &RecordKey,
    authoritative: Option<&ProjectionState>,
    current: Option<&EffectiveOptimisticProjection>,
) -> Result<(Option<OptimisticProjectionState>, OptimisticUncertainty), ProjectionCompositionError>
{
    if let Some(current) = current {
        current.validate()?;
        if current.state.record_key() != record_key {
            return Err(ProjectionCompositionError::RecordKeyMismatch);
        }
        return Ok((Some(current.state.clone()), current.uncertainty.clone()));
    }
    let Some(authoritative) = authoritative else {
        return Ok((None, OptimisticUncertainty::default()));
    };
    if authoritative.record_key() != record_key {
        return Err(ProjectionCompositionError::RecordKeyMismatch);
    }
    let state = match authoritative {
        ProjectionState::Complete(document) => {
            let mut document = document.clone();
            derive_sort_facts(&mut document);
            document.canonicalize();
            // A derived fact can take it past the attribute limit; `settle`
            // checks the composed document.
            OptimisticProjectionState::Complete(document)
        }
        ProjectionState::Incomplete {
            record_key,
            profile,
            partition,
            kind,
        } => OptimisticProjectionState::Incomplete {
            record_key: record_key.clone(),
            profile: profile.clone(),
            partition: partition.clone(),
            kind: *kind,
        },
    };
    Ok((Some(state), OptimisticUncertainty::default()))
}

fn apply_projection_mutation(
    state: &mut Option<OptimisticProjectionState>,
    uncertainty: &mut OptimisticUncertainty,
    mutation: &OptimisticProjectionMutation,
) -> Result<(), ProjectionCompositionError> {
    match mutation {
        OptimisticProjectionMutation::Replace(document) => {
            let mut document = document.clone();
            derive_sort_facts(&mut document);
            document.canonicalize();
            *state = Some(OptimisticProjectionState::Complete(document));
            *uncertainty = OptimisticUncertainty::default();
        }
        OptimisticProjectionMutation::Patch {
            record_key,
            profile,
            partition,
            exact,
            integers,
            sorts,
        } => {
            let Some(OptimisticProjectionState::Complete(document)) = state else {
                *state = Some(OptimisticProjectionState::Incomplete {
                    record_key: record_key.clone(),
                    profile: profile.clone(),
                    partition: partition.clone(),
                    kind: ProjectionIncompleteKind::Missing,
                });
                return Ok(());
            };
            if document.profile != *profile || document.partition != *partition {
                *state = Some(OptimisticProjectionState::Incomplete {
                    record_key: record_key.clone(),
                    profile: profile.clone(),
                    partition: partition.clone(),
                    kind: ProjectionIncompleteKind::Missing,
                });
                *uncertainty = OptimisticUncertainty::default();
                return Ok(());
            }
            patch_complete_document(document, exact, integers, sorts)?;
            uncertainty.clear(
                exact
                    .iter()
                    .map(|patch| patch.attribute.clone())
                    .chain(integers.iter().map(|patch| patch.attribute.clone()))
                    .chain(sorts.iter().map(|fact| fact.attribute.clone())),
            );
        }
        OptimisticProjectionMutation::PatchExact {
            record_key,
            profile,
            partition,
            remove,
            insert,
        } => {
            let Some(OptimisticProjectionState::Complete(document)) = state else {
                *state = Some(OptimisticProjectionState::Incomplete {
                    record_key: record_key.clone(),
                    profile: profile.clone(),
                    partition: partition.clone(),
                    kind: ProjectionIncompleteKind::Missing,
                });
                return Ok(());
            };
            if document.profile != *profile || document.partition != *partition {
                *state = Some(OptimisticProjectionState::Incomplete {
                    record_key: record_key.clone(),
                    profile: profile.clone(),
                    partition: partition.clone(),
                    kind: ProjectionIncompleteKind::Missing,
                });
                return Ok(());
            }
            // A member edit cannot establish completeness for an uncertain set.
            patch_exact_members(document, remove, insert);
        }
        OptimisticProjectionMutation::Delete {
            record_key,
            profile,
            partition,
        } => {
            *state = Some(OptimisticProjectionState::Deleted {
                record_key: record_key.clone(),
                profile: profile.clone(),
                partition: partition.clone(),
            });
            *uncertainty = OptimisticUncertainty::default();
        }
        OptimisticProjectionMutation::Unknown {
            record_key,
            profile,
            partition,
            affected_attributes,
        } => {
            if state
                .as_ref()
                .is_none_or(|state| state.profile() != profile || state.partition() != partition)
            {
                *state = Some(OptimisticProjectionState::Incomplete {
                    record_key: record_key.clone(),
                    profile: profile.clone(),
                    partition: partition.clone(),
                    kind: ProjectionIncompleteKind::Dirty,
                });
                *uncertainty = OptimisticUncertainty::default();
            }
            uncertainty.mark(affected_attributes);
        }
    }
    Ok(())
}

fn patch_complete_document(
    document: &mut IndexDocument,
    exact: &[ExactAttributePatch],
    integers: &[IntegerAttributePatch],
    sorts: &[IntegerFact],
) -> Result<(), ValidationError> {
    let patch = OptimisticProjectionMutation::Patch {
        record_key: document.record_key.clone(),
        profile: document.profile.clone(),
        partition: document.partition.clone(),
        exact: exact.to_vec(),
        integers: integers.to_vec(),
        sorts: sorts.to_vec(),
    };
    patch.validate()?;
    for patch in exact {
        document
            .exact_facts
            .retain(|fact| fact.attribute != patch.attribute);
        document
            .exact_facts
            .extend(
                patch
                    .values
                    .iter()
                    .cloned()
                    .map(|value| predicate_index::ExactFact {
                        attribute: patch.attribute.clone(),
                        value,
                    }),
            );
    }
    for patch in integers {
        document
            .integer_facts
            .retain(|fact| fact.attribute != patch.attribute);
        document
            .integer_facts
            .extend(
                patch
                    .values
                    .iter()
                    .copied()
                    .map(|value| predicate_index::IntegerFact {
                        attribute: patch.attribute.clone(),
                        value,
                    }),
            );
    }
    for fact in sorts {
        document
            .sort_facts
            .retain(|existing| existing.attribute != fact.attribute);
        document.sort_facts.push(fact.clone());
    }
    derive_sort_facts(document);
    document.canonicalize();
    Ok(())
}

/// Apply a bounded direct-field patch over complete authoritative facts.
///
/// A patch can preserve facts owned by another authority (for example a
/// relation-derived posting) only when the existing record is complete in the
/// same profile and partition. Otherwise it yields an explicit incomplete
/// state rather than fabricating missing facts. An invalid composed document
/// also degrades to an incomplete state instead of becoming queryable.
pub fn apply_authoritative_projection_patch(
    current: Option<&ProjectionState>,
    record_key: &RecordKey,
    profile: &Profile,
    partition: &Token,
    exact: &[ExactAttributePatch],
    integers: &[IntegerAttributePatch],
    sorts: &[IntegerFact],
) -> ProjectionState {
    let mut document = match current {
        Some(ProjectionState::Complete(document))
            if document.record_key == *record_key
                && document.profile == *profile
                && document.partition == *partition =>
        {
            document.clone()
        }
        Some(ProjectionState::Incomplete {
            record_key: existing_key,
            profile: existing_profile,
            partition: existing_partition,
            kind,
        }) if existing_key == record_key
            && existing_profile == profile
            && existing_partition == partition =>
        {
            return ProjectionState::Incomplete {
                record_key: record_key.clone(),
                profile: profile.clone(),
                partition: partition.clone(),
                kind: *kind,
            };
        }
        _ => {
            return ProjectionState::Incomplete {
                record_key: record_key.clone(),
                profile: profile.clone(),
                partition: partition.clone(),
                kind: ProjectionIncompleteKind::Missing,
            };
        }
    };

    match patch_complete_document(&mut document, exact, integers, sorts)
        .and_then(|()| document.validate())
    {
        Ok(()) => ProjectionState::Complete(document),
        Err(error) => ProjectionState::Incomplete {
            record_key: record_key.clone(),
            profile: profile.clone(),
            partition: partition.clone(),
            kind: invalid_kind(&error),
        },
    }
}

fn patch_exact_members(document: &mut IndexDocument, remove: &[ExactFact], insert: &[ExactFact]) {
    let remove = remove.iter().collect::<HashSet<_>>();
    document.exact_facts.retain(|fact| !remove.contains(fact));
    document.exact_facts.extend_from_slice(insert);
    derive_sort_facts(document);
    document.canonicalize();
}

/// Apply individual set-member edits without claiming a missing base is complete.
pub fn apply_authoritative_exact_members(
    current: Option<&ProjectionState>,
    record_key: &RecordKey,
    profile: &Profile,
    partition: &Token,
    remove: &[ExactFact],
    insert: &[ExactFact],
) -> ProjectionState {
    let mut state = apply_authoritative_projection_patch(
        current,
        record_key,
        profile,
        partition,
        &[],
        &[],
        &[],
    );
    if let ProjectionState::Complete(document) = &mut state {
        patch_exact_members(document, remove, insert);
        if let Err(error) = document.validate() {
            state = ProjectionState::Incomplete {
                record_key: record_key.clone(),
                profile: profile.clone(),
                partition: partition.clone(),
                kind: invalid_kind(&error),
            };
        }
    }
    state
}

/// Atomic change to one normalized record's generic projection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectionMutation {
    /// Replace all prior facts and mark the record complete.
    Replace(IndexDocument),
    /// Patch selected fact attributes while preserving a complete same-profile base.
    Patch {
        /// Normalized record key.
        record_key: RecordKey,
        /// Active profile.
        profile: Profile,
        /// Entity partition.
        partition: Token,
        /// Complete replacements for exact-value attributes.
        exact: Vec<ExactAttributePatch>,
        /// Complete replacements for integer-membership attributes.
        integers: Vec<IntegerAttributePatch>,
        /// Complete replacements for integer sort attributes.
        sorts: Vec<IntegerFact>,
    },
    /// Remove queryable facts and retain an explicit incomplete marker.
    MarkIncomplete {
        /// Normalized record key.
        record_key: RecordKey,
        /// Active profile.
        profile: Profile,
        /// Entity partition.
        partition: Token,
        /// Why local evaluation is unsafe.
        kind: ProjectionIncompleteKind,
    },
    /// Delete projection state for a deleted normalized record.
    Delete(RecordKey),
    /// Edit individual exact-set members while preserving other contributors.
    PatchExact {
        /// Normalized record key.
        record_key: RecordKey,
        /// Projection profile.
        profile: Profile,
        /// Entity partition.
        partition: Token,
        /// Members to remove before inserting replacements.
        remove: Vec<ExactFact>,
        /// Members to insert idempotently.
        insert: Vec<ExactFact>,
    },
}

impl ProjectionMutation {
    /// Read the affected normalized record key.
    pub fn record_key(&self) -> &RecordKey {
        match self {
            Self::Replace(document) => &document.record_key,
            Self::Patch { record_key, .. }
            | Self::MarkIncomplete { record_key, .. }
            | Self::PatchExact { record_key, .. }
            | Self::Delete(record_key) => record_key,
        }
    }
}

/// Apply authoritative projection mutations to materialized projection states.
///
/// Replacement documents are canonicalized before becoming authoritative so
/// no-op detection and every storage implementation compare and persist the
/// same value.
pub fn apply_authoritative_projection_mutations(
    states: &mut HashMap<RecordKey, ProjectionState>,
    mutations: &[ProjectionMutation],
) {
    for mutation in mutations {
        let key = mutation.record_key().clone();
        let state = match mutation {
            ProjectionMutation::Replace(document) => {
                let mut document = document.clone();
                let derived = derive_sort_facts(&mut document);
                document.canonicalize();
                // A derived fact can take a replacement past its attribute
                // limit; storage would refuse to write it.
                let error = if derived {
                    document.validate().err()
                } else {
                    None
                };
                match error {
                    Some(error) => Some(ProjectionState::Incomplete {
                        record_key: document.record_key,
                        profile: document.profile,
                        partition: document.partition,
                        kind: invalid_kind(&error),
                    }),
                    None => Some(ProjectionState::Complete(document)),
                }
            }
            ProjectionMutation::Patch {
                record_key,
                profile,
                partition,
                exact,
                integers,
                sorts,
            } => Some(apply_authoritative_projection_patch(
                states.get(record_key),
                record_key,
                profile,
                partition,
                exact,
                integers,
                sorts,
            )),
            ProjectionMutation::MarkIncomplete {
                record_key,
                profile,
                partition,
                kind,
            } => Some(ProjectionState::Incomplete {
                record_key: record_key.clone(),
                profile: profile.clone(),
                partition: partition.clone(),
                kind: *kind,
            }),
            ProjectionMutation::Delete(_) => None,
            ProjectionMutation::PatchExact {
                record_key,
                profile,
                partition,
                remove,
                insert,
            } => Some(apply_authoritative_exact_members(
                states.get(record_key),
                record_key,
                profile,
                partition,
                remove,
                insert,
            )),
        };
        if let Some(state) = state {
            states.insert(key, state);
        } else {
            states.remove(&key);
        }
    }
}

/// Result of exact local index execution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PredicateQueryResult {
    /// Every known authoritative record in the queried profile/partitions was complete.
    Complete(Vec<RecordKey>),
    /// Complete effective result including one or more durable optimistic layers.
    Optimistic(Vec<RecordKey>),
    /// At least one relevant projection was dirty, missing, or incompatible.
    Incomplete,
}

/// Storage capability for atomic normalized-record and generic-projection changes.
pub trait PredicateIndexStorage: Storage {
    /// Atomically delete normalized records and their projection state.
    fn delete_batch_with_projections(
        &mut self,
        keys: &[EntityKey<'static>],
        projection_keys: &[RecordKey],
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Atomically delete records and apply dependent projection changes.
    fn delete_batch_with_projection_changes(
        &mut self,
        keys: &[EntityKey<'static>],
        projections: Vec<ProjectionMutation>,
    ) -> impl Future<Output = Result<(), Self::Error>> + MaybeSend;

    /// Reconcile bounded server membership with complete local candidates.
    /// Unlike an exact query, unrelated incomplete projections do not block it.
    fn reconcile_predicate_index(
        &self,
        query: &ValidatedIndexQuery,
        baseline: &[reconciliation::PredicateBaselineEntry],
    ) -> impl Future<Output = Result<reconciliation::PredicateReconciliation, Self::Error>> + MaybeSend;

    /// Execute a validated generic query or report an incomplete local scope.
    fn query_predicate_index(
        &self,
        query: &ValidatedIndexQuery,
    ) -> impl Future<Output = Result<PredicateQueryResult, Self::Error>> + MaybeSend;

    /// Whether this storage is still writing `attribute` facts into the
    /// documents it stored before it had them. Until it is done, a query
    /// that reads `attribute` would leave those documents out, so hosts
    /// answer it from the server. Storage that writes every fact with its
    /// document never is.
    fn backfilling(&self, _attribute: &Token) -> bool {
        false
    }

    /// Writes every `attribute` fact [`Self::backfilling`] still reports
    /// missing, now, so a server page read next as evidence of what the
    /// documents hold finds each of them. Returns how many batches it wrote:
    /// none from storage that is not backfilling `attribute`.
    fn finish_backfill(&self, _attribute: &Token) -> Result<u64, Self::Error> {
        Ok(0)
    }

    /// The shadows composed before the backfill of `attribute` ended that are
    /// still uncertain of it: they may lack its facts or hold stale ones until
    /// their next composition. A query that reads `attribute` leaves them out
    /// as uncertain, so hosts answer it from the server while any is left, and
    /// a first page decides their records from their stored documents. Storage
    /// that writes every fact with its document has none; any storage has
    /// none once it reports none.
    fn doubted_shadows(&self, _attribute: &Token) -> Result<Vec<RecordKey>, Self::Error> {
        Ok(Vec::new())
    }
}
