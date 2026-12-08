---
pr: 13875
title: "fix(hosted_runtimes): log a failed golden once, not on every pass"
date: 2026-12-04
area: "hosted_runtimes"
crates:
  - "hosted_runtimes"
paths:
  - "crates/ai/teammates/hosted_runtimes/core/src/operator.rs"
  - "crates/ai/teammates/hosted_runtimes/core/src/operator/goldens.rs"
  - "crates/ai/teammates/hosted_runtimes/core/src/operator/test/image_upgrade.rs"
  - "crates/ai/teammates/hosted_runtimes/core/src/spec.rs"
severity: internal
source: written
---

# fix(hosted_runtimes): log a failed golden once, not on every pass

[#13875](https://github.com/macro-inc/macro/pull/13875), merged 2026-12-04.

## Symptom

A golden whose build failed was logged at `error` on every goldens pass, once
a minute per replica, for as long as it stayed failed, burying other errors.

## Root cause

The goldens pass deliberately leaves a failed golden alone (a create or an
image upgrade retries it), but it logged the failure each time it read the
golden's state, with nothing remembering it had already reported it.

## Fix

The operator keeps the goldens it last found failed, per replica, next to its
other per-replica pass state. The pass logs the `error` only when a golden
becomes failed, and an `info` once when it stops being failed. The pass's
`failed` count and span field are unchanged.

## How it was found

Code reading.

## Prevention

`the_goldens_pass_remembers_a_failed_golden_until_it_is_no_longer_failed`
runs the pass over a golden that stays failed for two passes and then is
ready, and checks the failure is remembered once and then forgotten.

## Prior art

- #13273 added the goldens pass and its per-pass `error` log.
- #3092 suppressed a different noisy log; no shared root cause.
