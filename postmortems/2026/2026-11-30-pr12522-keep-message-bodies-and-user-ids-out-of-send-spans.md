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
source: backfilled
---

# fix(connection-gateway): keep message bodies and user ids out of send spans

[#12522](https://github.com/macro-inc/macro/pull/12522), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

`send_message_handler` (`POST /message/send/{entity_type}/{entity_id}`) and `send_message_to_entity` captured their arguments through `#[tracing::instrument]`'s `Debug`: the target `Entity`, whose id is an email for a user entity, and the request body, which is message content. Every push to a user (an agent teammate invite sends several) exported both.

## Fix

Both spans use `skip_all` with explicit fields: `entity_type`, `entity_id` only when the entity is not a user, `message_type`, and `message_bytes` on the send. The batch send handlers already record only counts and kinds. Telemetry only.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
