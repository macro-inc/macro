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
source: enriched
---

# fix(connection-gateway): replace timing logs with spans

[#5424](https://github.com/macro-inc/macro/pull/5424), merged 2026-08-05.

## Symptom

_not recorded_

## Root cause

The connection gateway's batch handlers timed work with `Instant` and emitted elapsed-time logs without structured batch context.

## Fix

Instrument the batch handlers in `api/message/mod.rs` with batch kind and message count. Trace delivery with local and remote connection counts and retain structured failure logs.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
