---
pr: 11789
title: "fix(connection_gateway): mark a connection seen before its loop runs"
date: 2026-11-22
area: "connection_gateway"
crates:
  - "connection_gateway"
  - "email_e2e"
paths:
  - "crates/email_e2e/tests/focus.rs"
  - "services/connection_gateway/AGENTS.md"
  - "services/connection_gateway/src/api/connection.rs"
  - "services/connection_gateway/src/main.rs"
  - "services/connection_gateway/src/service/seen.rs"
  - "services/connection_gateway/src/service/seen/test.rs"
severity: user-facing
source: enriched
---

# fix(connection_gateway): mark a connection seen before its loop runs

[#11789](https://github.com/macro-inc/macro/pull/11789), merged 2026-11-22.

## Symptom

A WebSocket that closed immediately could fail to record that its user was seen. An email Focus scenario could also miss a completed backfill pass.

## Root cause

The first seen mark was inside a future that might never be polled before the connection's select loop ended. The test only started observing logs after the app open returned.

## Fix

Record the opening sighting synchronously in `SeenRecorder::mark_while_open` and return the periodic future separately. Move the Focus scenario's log mark ahead of opening the app.

## How it was found

_not recorded_

## Prevention

Add the unpolled connection regression in `services/connection_gateway/src/service/seen/test.rs` and update `crates/email_e2e/tests/focus.rs`.

## Prior art

- [#11660](https://github.com/macro-inc/macro/pull/11660): Added the gateway seen recorder and away-owner test.
