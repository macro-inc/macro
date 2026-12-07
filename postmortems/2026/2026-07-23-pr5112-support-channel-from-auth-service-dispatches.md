---
pr: 5112
title: "fix(support): support channel from auth service dispatches notification"
date: 2026-07-23
area: "support"
crates:
  - "authentication_service"
paths:
  - "Cargo.lock"
  - "services/authentication_service/Cargo.toml"
  - "services/authentication_service/src/api/context.rs"
  - "services/authentication_service/src/main.rs"
severity: user-facing
source: enriched
---

# fix(support): support channel from auth service dispatches notification

[#5112](https://github.com/macro-inc/macro/pull/5112), merged 2026-07-23.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Wire the authentication service's channel service through `SpawnedChannelEventDispatcher` in `services/authentication_service/src/api/context.rs`. Add startup wiring and the gateway client dependency for channel side effects.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
