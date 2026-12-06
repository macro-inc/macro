---
pr: 9282
title: "fix(connection-gateway): fix connectivity bug"
date: 2026-11-01
area: "connection-gateway"
crates:
  - "connection_gateway"
paths:
  - ".github/workspace-dep-closures.json"
  - "Cargo.lock"
  - "services/connection_gateway/AGENTS.md"
  - "services/connection_gateway/Cargo.toml"
  - "services/connection_gateway/src/api/connection.rs"
  - "services/connection_gateway/src/api/connection/messages.rs"
  - "services/connection_gateway/src/constants.rs"
  - "services/connection_gateway/src/context.rs"
  - "services/connection_gateway/src/main.rs"
  - "services/connection_gateway/src/service/entity_grants.rs"
  - "services/connection_gateway/src/service/entity_grants/test.rs"
  - "services/connection_gateway/src/service/mod.rs"
  - "services/connection_gateway/src/service/stream_event.rs"
severity: user-facing
source: enriched
---

# fix(connection-gateway): fix connectivity bug

[#9282](https://github.com/macro-inc/macro/pull/9282), merged 2026-11-01.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The connection gateway initializes `EntityGrants` for each authenticated connection. `entity_grants.rs` uses the entity access service to authorize tracked subscriptions, and the WebSocket loop rechecks grants that may have been lost.

## How it was found

_not recorded_

## Prevention

`services/connection_gateway/src/service/entity_grants/test.rs` adds grant admission coverage.

## Prior art

None found.
