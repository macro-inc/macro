//! Resolution and tighten-only, as pure functions over a policy's entries.
//!
//! The most specific setting wins: the session's entry for the method, then
//! the policy's entry for the method, for its entity and kind, for its kind,
//! and otherwise [`FALLBACK_STATE`]. A method the catalog doesn't know is
//! denied, whatever any entry says.

#[cfg(test)]
pub(crate) mod test;

use std::collections::HashMap;

use super::model::{
    EntryChanges, EntrySet, EntryWrite, FALLBACK_STATE, Kind, MatchedLevel, MethodKey,
    PermissionError, PermissionState, PolicyEntry, Resolution, SessionEntry, SetBy, Target,
};
use super::ports::Catalog;

/// A policy's entries by target.
pub struct PolicyIndex<'a>(HashMap<&'a Target, PermissionState>);

impl<'a> PolicyIndex<'a> {
    /// Index `entries`.
    pub fn new(entries: &'a [PolicyEntry]) -> Self {
        Self(
            entries
                .iter()
                .map(|entry| (&entry.target, entry.state))
                .collect(),
        )
    }

    fn get(&self, target: &Target) -> Option<PermissionState> {
        self.0.get(target).copied()
    }

    /// The state `target` takes from the levels above it, ignoring its own
    /// entry: what clearing it would leave.
    fn inherited(&self, catalog: &impl Catalog, target: &Target) -> PermissionState {
        match target {
            Target::Kind { .. } => FALLBACK_STATE,
            Target::EntityKind { kind, .. } => self.kind_state(*kind).0,
            Target::Method { method } => match catalog.method(method) {
                Some(class) => {
                    let entity_kind = Target::EntityKind {
                        entity: class.entity.clone(),
                        kind: class.kind,
                    };
                    match self.get(&entity_kind) {
                        Some(state) => state,
                        None => self.kind_state(class.kind).0,
                    }
                }
                // Unknown methods resolve to deny; nothing is looser than an
                // entry for one.
                None => PermissionState::Deny,
            },
        }
    }

    /// The state `target` resolves to now: its own entry, else inherited.
    fn current(&self, catalog: &impl Catalog, target: &Target) -> PermissionState {
        self.get(target)
            .unwrap_or_else(|| self.inherited(catalog, target))
    }

    fn kind_state(&self, kind: Kind) -> (PermissionState, MatchedLevel) {
        match self.get(&Target::Kind { kind }) {
            Some(state) => (state, MatchedLevel::Kind),
            None => (FALLBACK_STATE, MatchedLevel::Default),
        }
    }
}

/// How `method` resolves under `policy` and the session's entries.
pub fn resolve_method(
    catalog: &impl Catalog,
    policy: &PolicyIndex<'_>,
    session: &[SessionEntry],
    method: &str,
) -> Resolution {
    let resolution = |state, matched| Resolution {
        method: method.to_owned(),
        state,
        matched,
    };

    let Ok(key) = MethodKey::parse(method) else {
        return resolution(PermissionState::Deny, MatchedLevel::UnknownMethod);
    };
    let Some(class) = catalog.method(&key) else {
        return resolution(PermissionState::Deny, MatchedLevel::UnknownMethod);
    };

    if let Some(entry) = session.iter().find(|entry| entry.method == key) {
        return resolution(entry.state, MatchedLevel::Session);
    }

    if let Some(state) = policy.get(&Target::Method { method: key }) {
        return resolution(state, MatchedLevel::Method);
    }

    let entity_kind = Target::EntityKind {
        entity: class.entity.clone(),
        kind: class.kind,
    };
    if let Some(state) = policy.get(&entity_kind) {
        return resolution(state, MatchedLevel::EntityKind);
    }

    let (state, matched) = policy.kind_state(class.kind);
    resolution(state, matched)
}

/// Check `changes` against the catalog and the request limits: every target
/// set names something the SDK has, and no target is set twice or both set
/// and cleared. Clears may name targets the catalog no longer has, so stale
/// entries can be removed.
pub fn validate_changes(
    catalog: &impl Catalog,
    changes: &EntryChanges,
) -> Result<(), PermissionError> {
    let count = changes.set.len() + changes.clear.len();
    if count == 0 || count > super::model::MAX_CHANGES {
        return Err(PermissionError::Invalid(format!(
            "send between 1 and {} changes",
            super::model::MAX_CHANGES
        )));
    }

    let mut seen = std::collections::HashSet::new();
    let targets = changes
        .set
        .iter()
        .map(|entry| &entry.target)
        .chain(&changes.clear);
    for target in targets {
        if !seen.insert(target) {
            return Err(PermissionError::Invalid(format!(
                "{} is changed more than once",
                target.key()
            )));
        }
    }

    let unknown: Vec<Target> = changes
        .set
        .iter()
        .map(|entry| &entry.target)
        .filter(|target| !known_target(catalog, target))
        .cloned()
        .collect();
    if !unknown.is_empty() {
        return Err(PermissionError::UnknownTarget(unknown));
    }

    Ok(())
}

fn known_target(catalog: &impl Catalog, target: &Target) -> bool {
    match target {
        Target::Kind { .. } => true,
        Target::EntityKind { entity, .. } => catalog.has_entity(entity),
        Target::Method { method } => catalog.method(method).is_some(),
    }
}

/// The writes `changes` makes to a policy whose entries are `entries`, as
/// `set_by`. A person may set and clear anything. An agent may only tighten:
/// every target it sets must end at least as strict as it resolves now (an
/// entry it sets beneath a stricter kind or entity would loosen it), and it
/// may not clear anything. Setting a target to the state its entry already
/// has writes nothing, so an agent repeating a person's choice doesn't take
/// it over.
pub fn plan_writes(
    catalog: &impl Catalog,
    entries: &[PolicyEntry],
    changes: &EntryChanges,
    set_by: SetBy,
) -> Result<Vec<EntryWrite>, PermissionError> {
    let index = PolicyIndex::new(entries);

    if set_by == SetBy::Agent {
        if !changes.clear.is_empty() {
            return Err(PermissionError::NeedsPerson);
        }

        let loosened: Vec<Target> = changes
            .set
            .iter()
            .filter(|entry| entry.state < index.current(catalog, &entry.target))
            .map(|entry| entry.target.clone())
            .collect();
        if !loosened.is_empty() {
            return Err(PermissionError::WouldLoosen(loosened));
        }
    }

    let sets = changes
        .set
        .iter()
        .filter(|EntrySet { target, state }| index.get(target) != Some(*state))
        .map(|EntrySet { target, state }| EntryWrite::Set {
            target: target.clone(),
            state: *state,
        });
    let clears = changes
        .clear
        .iter()
        .filter(|target| index.get(target).is_some())
        .map(|target| EntryWrite::Clear(target.clone()));

    Ok(sets.chain(clears).collect())
}
