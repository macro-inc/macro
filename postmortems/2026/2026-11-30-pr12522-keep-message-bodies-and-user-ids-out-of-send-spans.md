---
pr: 12522
title: "fix(connection-gateway): keep message bodies and user ids out of send spans"
date: 2026-11-30
area: "connection-gateway"
crates:
  - "connection_gateway"
paths:
  - "services/connection_gateway/src/api/message.rs"
  - "services/connection_gateway/src/service/sender.rs"
severity: user-facing
source: enriched
---

# fix(connection-gateway): keep message bodies and user ids out of send spans

[#12522](https://github.com/macro-inc/macro/pull/12522), merged 2026-11-30.

## Symptom

Gateway send spans could contain message bodies and email-based user identifiers.

## Root cause

The tracing attributes on `send_message_handler` and `send_message_to_entity` captured their request arguments through Debug.

## Fix

Both functions explicitly select span fields instead of logging arguments. They record entity and message types, a non-user entity ID, and message length on the send path.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
