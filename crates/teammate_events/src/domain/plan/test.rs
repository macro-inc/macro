use super::*;
use crate::domain::policy::STANDARD_RETENTION;

#[test]
fn an_emit_inserts_replaces_overflows_or_drops() {
    let every = EventPolicy {
        wakes: true,
        coalesce: Coalesce::Never,
        retention: STANDARD_RETENTION,
    };
    let latest = EventPolicy {
        wakes: false,
        coalesce: Coalesce::Latest("computer.control:drive-1".to_owned()),
        retention: STANDARD_RETENTION,
    };
    let cases = [
        // (policy, count, same key, overflowed) => plan
        (&every, 0, None, false, Plan::Insert),
        (&every, 1_999, None, false, Plan::Insert),
        (&every, 2_000, None, false, Plan::Overflow),
        (&every, 2_001, None, true, Plan::Drop),
        // A kind that never coalesces ignores a row sharing its key.
        (&every, 3, Some(2), false, Plan::Insert),
        (&latest, 0, None, false, Plan::Insert),
        (&latest, 3, Some(2), false, Plan::Replace(2)),
        // Replacing doesn't grow the log, so the cap doesn't stop it.
        (&latest, 2_000, Some(7), false, Plan::Replace(7)),
        (&latest, 2_001, Some(7), true, Plan::Replace(7)),
        (&latest, 2_000, None, false, Plan::Overflow),
        (&latest, 2_001, None, true, Plan::Drop),
    ];
    for (policy, count, same_coalesce_key, overflowed, expected) in cases {
        let unacked = Unacked {
            count,
            same_coalesce_key,
            overflowed,
        };
        assert_eq!(plan(policy, &unacked), expected, "{policy:?} {unacked:?}");
    }
}
