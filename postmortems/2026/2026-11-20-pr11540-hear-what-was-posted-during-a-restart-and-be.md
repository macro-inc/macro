---
pr: 11540
title: "fix(starter-agent): hear what was posted during a restart, and be healthy only once listening"
date: 2026-11-20
area: "starter-agent"
crates:
  - "muppet"
  - "sdk"
  - "sdk-mcp"
  - "starter-agent"
paths:
  - "packages/muppet/utilities/macro/chat/index.ts"
  - "packages/muppet/utilities/macro/chat/test/incoming.test.ts"
  - "packages/sdk-mcp/src/__snapshots__/tools.entity.json"
  - "packages/sdk-mcp/src/__snapshots__/tools.method.json"
  - "packages/sdk/src/entities/channels/namespace.test.ts"
  - "packages/sdk/src/entities/channels/namespace.ts"
  - "packages/starter-agent/ENGINEERING.md"
  - "packages/starter-agent/behavior/capabilities/chat/DESIGN.md"
  - "packages/starter-agent/behavior/capabilities/chat/context.ts"
  - "packages/starter-agent/behavior/capabilities/chat/history.ts"
  - "packages/starter-agent/behavior/capabilities/chat/macro.ts"
  - "packages/starter-agent/behavior/capabilities/chat/test/incoming.test.ts"
  - "packages/starter-agent/behavior/capabilities/chat/test/listener.test.ts"
  - "packages/starter-agent/behavior/capabilities/chat/test/queue.test.ts"
  - "packages/starter-agent/behavior/capabilities/heartbeat/restart.ts"
  - "packages/starter-agent/behavior/capabilities/heartbeat/test/restart.test.ts"
  - "packages/starter-agent/behavior/capabilities/people/test/wiring.test.ts"
  - "packages/starter-agent/behavior/events/handlers/chat.ts"
  - "packages/starter-agent/behavior/events/sources/chat.ts"
  - "packages/starter-agent/cli.ts"
severity: user-facing
source: enriched
---

# fix(starter-agent): hear what was posted during a restart, and be healthy only once listening

[#11540](https://github.com/macro-inc/macro/pull/11540), merged 2026-11-20.

## Symptom

The starter agent could miss messages during its own restart. A boot could also count as healthy before chat worked.

## Root cause

Chat depended on a live event stream and had no durable progress cursor. Boot health did not wait for stream readiness and a service round trip.

## Fix

Persist chat progress, resume from the stored event, and catch up using bounded reads of active channels through `ChannelNamespace.activeSince`. Require the stream and a successful round trip before accepting the boot as healthy.

## How it was found

_not recorded_

## Prevention

`starter-agent/behavior/capabilities/chat/test/listener.test.ts`, `incoming.test.ts`, and `heartbeat/test/restart.test.ts` cover restart recovery and readiness. `packages/sdk/src/entities/channels/namespace.test.ts` covers active channel selection.

## Prior art

- [#11308](https://github.com/macro-inc/macro/pull/11308): Added reconnect and history catch-up for live stream drops.
