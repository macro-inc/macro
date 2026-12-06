//! The `Clock` contract.

use connector_core::ports::outbound::Clock;

/// Plausible Unix seconds (after 2020) that never go backwards.
pub fn clock<C: Clock + ?Sized>(clock: &C) {
    let _ = clock;
    todo!("contracts::clock")
}
