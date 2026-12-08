---
pr: 4411
title: "fix(local): ensure resources just run_dev"
date: 2026-06-30
area: "local"
crates: []
paths:
  - "rust/cloud-storage/tools/xtask/src/local/mod.rs"
severity: user-facing
source: enriched
---

# fix(local): ensure resources just run_dev

[#4411](https://github.com/macro-inc/macro/pull/4411), merged 2026-06-30.

## Symptom

_not recorded_

## Root cause

In `tools/xtask/src/local/mod.rs`, `run_stack` ensured external resources only when the selected mode ran local infrastructure.

## Fix

Ensure the external resources for every stack mode. The dev runner now runs that setup even when it skips local infrastructure.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
