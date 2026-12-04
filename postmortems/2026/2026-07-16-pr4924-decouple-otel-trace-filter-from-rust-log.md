---
pr: 4924
title: "fix(macro_entrypoint): decouple otel trace filter from RUST_LOG"
date: 2026-07-16
area: "macro_entrypoint"
crates:
  - "macro_entrypoint"
paths:
  - "crates/macro_entrypoint/src/lib.rs"
severity: user-facing
source: backfilled
---

# fix(macro_entrypoint): decouple otel trace filter from RUST_LOG

[#4924](https://github.com/macro-inc/macro/pull/4924), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The `RUST_LOG` `EnvFilter` was attached at the Registry level, so lowering it to `warn` in Doppler dropped `#[tracing::instrument]` spans (INFO by default) before the otel layer saw them — this is what killed cloud-storage APM traces on 7/15. Filters are now per-layer: logs keep following `RUST_LOG`, spans follow the new optional `OTEL_TRACE_FILTER` (EnvFilter syntax, defaults to `info` when unset or invalid).

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
