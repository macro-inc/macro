//! The `Clock` contract.

use connector_core::ports::outbound::Clock;

/// 2020-01-01T00:00:00Z.
const EARLIEST: u64 = 1_577_836_800;
/// 2100-01-01T00:00:00Z: a clock past this is counting milliseconds.
const LATEST: u64 = 4_102_444_800;
/// Reads in the `monotonic` case.
const READS: usize = 100;

/// Plausible Unix seconds (after 2020) that never go backwards.
///
/// Case by case (each panics as `clock/<case>`): `plausible`, seconds between
/// 2020 and 2100 (so not milliseconds); `monotonic`, successive reads never
/// decrease.
pub fn clock<C: Clock + ?Sized>(clock: &C) {
    let now = clock.now();
    assert!(
        (EARLIEST..LATEST).contains(&now),
        "clock/plausible: {now} is not Unix seconds between 2020 and 2100"
    );
    let mut last = now;
    for _ in 0..READS {
        let next = clock.now();
        assert!(
            next >= last,
            "clock/monotonic: the clock went back from {last} to {next}"
        );
        last = next;
    }
}
