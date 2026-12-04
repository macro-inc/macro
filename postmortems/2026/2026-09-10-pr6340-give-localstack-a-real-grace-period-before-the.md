---
pr: 6340
title: "fix(local-stack): give LocalStack a real grace period before the health gate"
date: 2026-09-10
area: "local-stack"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
severity: internal
source: backfilled
---

# fix(local-stack): give LocalStack a real grace period before the health gate

[#6340](https://github.com/macro-inc/macro/pull/6340), merged 2026-09-10.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Raise `start_period`. Docker doesn't count failures inside it against `retries`, so a slow boot can't fail the stack while a fast one still reports healthy on its first probe — it costs nothing on a healthy machine. `start_interval` polls every 2s inside that window so a normal boot is detected promptly rather than waiting out the 10s `interval`.

## How it was found

_not recorded_

## Prevention

Two cold boots with this change, each tearing down and recreating the container:

| run | infra stage | localstack |
| --- | --- | --- |
| A | `Starting infra (docker compose up -d --wait) Done 1m31s` | healthy |
| B | `Starting infra (docker compose up -d --wait) Done 1m30s` | healthy |

Run B completed the full `just stack up` (exit 0, 34 containers, frontend serving). Two runs without this change failed the same gate. Also `cargo check -p xtask_local --features local-stack` and `just check` — clean.

## Prior art

_not recorded_
