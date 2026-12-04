---
pr: 5424
title: "fix(connection-gateway): replace timing logs with spans"
date: 2026-08-05
area: "connection-gateway"
crates:
  - "connection_gateway"
paths:
  - "services/connection_gateway/src/api/message/mod.rs"
  - "services/connection_gateway/src/service/sender.rs"
severity: user-facing
source: backfilled
---

# fix(connection-gateway): replace timing logs with spans

[#5424](https://github.com/macro-inc/macro/pull/5424), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Instrument existing batch handlers with batch kind and message count.
- Trace the real connection-delivery operation with local and remote connection counts.
- Preserve structured failure logging and remove tracing-only test dependencies.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
