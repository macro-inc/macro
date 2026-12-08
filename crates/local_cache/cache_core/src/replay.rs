//! Application-owned optimistic replay over generic, explicitly requested records.

use crate::{document::Selection, value::EntityKey};
use serde_json::Value;
use std::collections::BTreeMap;

/// One record projection requested by an application replay adapter.
#[derive(Clone)]
pub struct ReplayRead {
    /// Stable normalized record identity.
    pub key: EntityKey<'static>,
    /// GraphQL object type used to denormalize the projection.
    pub type_name: String,
    /// Fields needed by the application rule.
    pub selections: Vec<Selection>,
}

/// The current replay inputs, without access to storage or engine internals.
pub struct ReplayContext<'a> {
    /// Durable authored intent, interpreted only by the application adapter.
    pub recipe: &'a Value,
    /// The original optimistic mutation response.
    pub authored: &'a Value,
    /// Prepared mutation selections.
    pub selections: &'a [Selection],
    /// Requested projections, including explicit misses.
    pub records: &'a BTreeMap<EntityKey<'static>, Option<Value>>,
}

/// One step in a bounded, demand-driven application replay.
pub enum ReplayStep {
    /// Read explicit identities before evaluating the application rule again.
    Read(Vec<ReplayRead>),
    /// Normalize the rebased response through the ordinary engine path.
    Complete {
        /// Response including application-derived reciprocal or aggregate fields.
        data: Value,
        /// Missing parent links require targeted repair, not mutation rejection.
        allow_missing_parents: bool,
    },
}

/// Application policy registered by a host; generic engines have no default policy.
pub type OptimisticReplay = fn(ReplayContext<'_>) -> Result<ReplayStep, String>;
