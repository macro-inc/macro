---
pr: 1442
title: "fix local logging"
date: 2026-02-10
area: "unknown"
crates: []
paths:
  - "rust/cloud-storage/macro_entrypoint/src/lib.rs"
severity: user-facing
source: enriched
---

# fix local logging

[#1442](https://github.com/macro-inc/macro/pull/1442), merged 2026-02-10.

## Symptom

Logging behaved unexpectedly when running a service locally outside Docker.

## Root cause

The local subscriber branch in `MacroEntrypoint` had its environment filter disabled.

## Fix

`rust/cloud-storage/macro_entrypoint/src/lib.rs` reinstates `with_env_filter(EnvFilter::from_default_env())` in the local subscriber. This restores filtering from the environment.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
