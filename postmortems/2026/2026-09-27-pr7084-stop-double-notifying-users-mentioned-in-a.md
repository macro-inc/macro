---
pr: 7084
title: "fix(agent_harness): stop double-notifying users mentioned in a channel prompt"
date: 2026-09-27
area: "agent_harness"
crates:
  - "agent_harness"
  - "agent_session"
  - "sdk"
  - "web"
paths:
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/index.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/sessionMentionedMetadata.ts"
  - "apps/web/src/lib/service-clients/service-storage/generated/schemas/sessionMentionedMetadataOriginMessageId.ts"
  - "apps/web/src/lib/service-clients/service-storage/openapi.json"
  - "crates/agent_harness/src/domain/notifications.rs"
  - "crates/agent_harness/src/domain/notifications/test.rs"
  - "crates/agent_harness/src/domain/service/lifecycle_events.rs"
  - "crates/agent_harness/src/domain/service/queue.rs"
  - "crates/agent_harness/src/domain/service/test.rs"
  - "crates/agent_session/src/domain/events.rs"
  - "crates/agent_session/src/domain/events/test.rs"
  - "packages/sdk/generated/storage/types.gen.ts"
  - "packages/sdk/specs/storage.json"
severity: user-facing
source: enriched
---

# fix(agent_harness): stop double-notifying users mentioned in a channel prompt

[#7084](https://github.com/macro-inc/macro/pull/7084), merged 2026-09-27.

## Symptom

A user mentioned in a channel message that also dispatched an agent could receive two notifications for the same mention.

## Root cause

The channel post and the harness prompt both published mention notifications. The harness fact did not tell its planner that the prompt came from an already-notified message.

## Fix

`queue.rs` and `lifecycle_events.rs` carry the originating message ID into `SessionMentionedMetadata`. `plan_mentioned` in `crates/agent_harness/src/domain/notifications.rs` suppresses the duplicate when that ID is present.

## How it was found

_not recorded_

## Prevention

`crates/agent_harness/src/domain/notifications/test.rs` covers suppressing mentions with a message origin, and `domain/service/test.rs` checks origin propagation in lifecycle events.

## Prior art

None found.
