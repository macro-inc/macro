---
pr: 9726
title: "fix(connection-gateway): skip and retire malformed connection rows on read"
date: 2026-11-05
area: "connection-gateway"
crates:
  - "connection_gateway"
paths:
  - "services/connection_gateway/AGENTS.md"
  - "services/connection_gateway/src/service/dynamodb.rs"
  - "services/connection_gateway/src/service/dynamodb/tests.rs"
severity: user-facing
source: enriched
---

# fix(connection-gateway): skip and retire malformed connection rows on read

[#9726](https://github.com/macro-inc/macro/pull/9726), merged 2026-11-05.

## Symptom

A realtime notification-delete batch could return HTTP 500 because one stored connection was malformed.

## Root cause

The gateway deserialized all rows for an entity together, so a legacy row missing required fields such as `entity_type` failed the whole batch.

## Fix

`service/dynamodb.rs` parses entries independently and skips malformed rows. It conditionally deletes rows that are still missing required attributes and leaves complete but unrecognized records in storage.

## How it was found

_not recorded_

## Prevention

`services/connection_gateway/src/service/dynamodb/tests.rs` covers skipping and retiring malformed rows.

## Prior art

None found.
