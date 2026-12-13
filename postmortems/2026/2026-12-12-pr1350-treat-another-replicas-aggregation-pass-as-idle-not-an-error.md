---
pr: 1350
title: "fix(frecency): treat another replica's aggregation pass as idle, not an error"
date: 2026-12-12
area: "frecency"
crates:
  - "frecency"
paths:
  - "crates/entities/frecency/core/src/ports.rs"
  - "crates/entities/frecency/core/src/services.rs"
  - "crates/entities/frecency/outbound/src/postgres.rs"
  - "crates/entities/frecency/outbound/src/postgres/tests.rs"
severity: internal
source: written
---

# fix(frecency): treat another replica's aggregation pass as idle, not an error

[#1350](https://github.com/macro-inc/macro-internal/pull/1350).

## Symptom

The "Internal span errors abnormally high — connection-gateway" alert fired
repeatedly. Outside a database incident, the gateway's failed internal spans
were almost all `append_events_to_aggregate` saying another poller held the
frecency aggregation lock, tens an hour.

## Root cause

connection-gateway runs several replicas, each polling for frecency events;
only one may aggregate at a time (a session advisory lock). The others got
`PollerErr::DbLockErr`, which `append_events_to_aggregate`'s
`#[tracing::instrument(err)]` recorded as a failed span, so the normal state
counted as errors and moved the error band with traffic.

## Fix

The claim answers `None` when the lock is held, and the aggregator ends that
pass with zeroed stats and nothing to release. The lock and its exclusion are
unchanged.

## How it was found

Grouping prod connection-gateway error spans by name and message in Datadog
while working through the alert.

## Prevention

Unit test `a_lock_held_by_another_poller_is_not_an_error` (frecency_core); the
outbound lock tests assert `None` for the locked-out poller.

## Prior art

- [#2609](https://github.com/macro-inc/macro/pull/2609) (`fix(frecency): clean up stale transaction in poller to prevent deadlock`): the same poller's lock handling; kept the lock's exclusion.
