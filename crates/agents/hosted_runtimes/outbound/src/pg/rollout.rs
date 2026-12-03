//! Rollout compatibility for the release that made computers free.
//!
//! Replicas still running the billed code read every row this code writes.
//! They need a funding (`price_id` or `comp_reason`) and a `state.billing`,
//! so rows are written as comped: those replicas then charge, bill or
//! retain nothing. The follow-up that drops the billing columns removes
//! this module, once no billed replica is left.

use serde_json::{Value, json};

use hosted_runtimes_core::lifecycle::ComputerState;

/// The comp reason a billed replica reads on every new computer and
/// reservation.
pub(super) const COMP_REASON: &str = "free";

/// Timer kinds only a billed replica schedules. Due timers of these kinds
/// are left alone; the follow-up migration deletes them.
pub(super) const BILLED_TIMER_KINDS: [&str; 4] = [
    "billing_ends",
    "past_due_grace",
    "retention_expired",
    "charge_unsettled",
];

/// `state` as stored: the lifecycle state, plus the comped billing a
/// billed replica expects beside it. This code ignores both fields when
/// it reads the row.
pub(super) fn stored_state(state: &ComputerState) -> Result<Value, serde_json::Error> {
    let mut stored = serde_json::to_value(state)?;
    if let Value::Object(fields) = &mut stored {
        fields.insert(
            "billing".to_owned(),
            json!({ "billing": "comped", "reason": COMP_REASON }),
        );
        fields.insert(
            "billing_changed_at".to_owned(),
            json!("1970-01-01T00:00:00Z"),
        );
    }
    Ok(stored)
}
