---
pr: 1277
title: "fix(observability): warn on runtime starvation only from 100 ms late"
date: 2026-12-12
area: "observability"
crates:
  - "macro_tower_layers"
paths:
  - "crates/platform/http/macro_tower_layers/src/lib.rs"
  - "crates/platform/http/macro_tower_layers/src/test.rs"
severity: internal
source: written
---

# fix(observability): warn on runtime starvation only from 100 ms late

[#1277](https://github.com/macro-inc/macro-internal/pull/1277).

## Symptom

About 232k "tokio runtime starvation detected" WARN logs a day across
services, mostly 7-41 ms delays with no CPU wait. The real starvation in
cloud-storage-service (median 233 ms runnable without a CPU) was lost among
them.

## Root cause

`spawn_starvation_detector` warned on any 250 ms tick more than 5 ms late.
The 5 ms margin was only jitter headroom, not a level at which a delay matters
to requests.

## Fix

WARN from 100 ms late (one CPU quota period), DEBUG from 5 ms, with the same
fields, and every tick's delay in the `tokio.runtime.tick_delay` histogram.

## How it was found

Production error logs: a review of the noisiest WARN lines over 24 hours.

## Prevention

Unit tests pin the severity boundaries and that a 99 ms late tick logs DEBUG,
not WARN.

## Prior art

- [#1810](https://github.com/macro-inc/macro/pull/1810): added the 5 ms grace
  for scheduling jitter; jitter headroom is not a severity threshold.
- [#10760](https://github.com/macro-inc/macro/pull/10760): added `cpu_wait_ms`
  and `cpu_run_ms` to tell throttling from blocked threads; this change keeps
  them on both levels.
