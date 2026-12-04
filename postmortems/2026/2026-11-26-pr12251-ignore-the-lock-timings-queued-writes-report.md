---
pr: 12251
title: "fix(cache-diff-fuzz): ignore the lock timings queued writes report"
date: 2026-11-26
area: "cache-diff-fuzz"
crates:
  - "cache-diff-fuzz"
  - "client"
paths:
  - "crates/client/cache-diff-fuzz/AGENTS.md"
  - "crates/client/cache-diff-fuzz/src/exec.rs"
  - "crates/client/cache-diff-fuzz/src/normalize.rs"
  - "crates/client/cache-diff-fuzz/src/normalize/test.rs"
severity: user-facing
source: backfilled
---

# fix(cache-diff-fuzz): ignore the lock timings queued writes report

[#12251](https://github.com/macro-inc/macro/pull/12251), merged 2026-11-26.

## Symptom

_not recorded_

## Root cause

Since queued writes started reporting their lock wait and hold (`engine: {lockWaitMs, lockHoldMs}` on enqueue and commit answers), the differential fuzzer hashes those timings into every trace. Timings differ from run to run, so every seed with a queued write differs, even when a build is compared with itself: on main, 199 of 200 seeds differ in a self-compare, which hides every real difference.

## Fix

- `Normalizer::answer` drops an answer's top-level `engine` when it holds only `lockWaitMs` / `lockHoldMs` numbers, then normalizes the rest as before. `exec.rs` records answers through it.
- Any other `engine` value, and anything inside response data (an aliased `engine` field, for one), is still compared.
- Tests: two runs of one write with different timings compare equal; a host that reports timings compares equal to one that does not; an `engine` that is not lock timings is compared; response data shaped like timings is compared. The first two fail without the change.
- The crate's `AGENTS.md` names the exception.

With this change, the same self-compare (seeds 1-200) has 0 differences.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
