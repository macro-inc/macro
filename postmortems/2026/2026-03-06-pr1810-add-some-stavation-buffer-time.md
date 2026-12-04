---
pr: 1810
title: "fix: add some stavation buffer time"
date: 2026-03-06
area: "repo"
crates: []
paths:
  - "rust/cloud-storage/macro_tower_layers/src/lib.rs"
severity: user-facing
source: enriched
---

# fix: add some stavation buffer time

[#1810](https://github.com/macro-inc/macro/pull/1810), merged 2026-03-06.

## Symptom

Scheduling delays just over the configured interval were counted as starvation.

## Root cause

`spawn_starvation_detector` in `macro_tower_layers/src/lib.rs` compared elapsed time directly with the interval.

## Fix

Add five milliseconds to the threshold. Only delays past the interval plus that grace period count as starvation.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
