---
pr: 11308
title: "fix(sdk,muppet): an agent keeps hearing its DMs after a backend restart"
date: 2026-11-20
area: "sdk,muppet"
crates:
  - "muppet"
  - "sdk"
  - "web"
  - "webhook"
paths:
  - "apps/web/patches/hey-api-openapi-ts-0.99.0.patch"
  - "crates/webhook/src/inbound/stream_router.rs"
  - "nix-support/node_modules-hashes.json"
  - "packages/muppet/api.json"
  - "packages/muppet/package.json"
  - "packages/muppet/utilities/macro/chat/index.ts"
  - "packages/muppet/utilities/macro/chat/test/incoming.test.ts"
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/generated/agent-harness/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/auth/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/calendar/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/cognition/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/connection/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/contacts/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/email/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/notification/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/properties/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/scheduled-action/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/search/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/static-files/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/storage/core/serverSentEvents.gen.ts"
  - "packages/sdk/generated/unfurl/core/serverSentEvents.gen.ts"
  - "packages/sdk/src/events/receiver.ts"
  - "packages/sdk/tests/events.test.ts"
severity: user-facing
source: enriched
---

# fix(sdk,muppet): an agent keeps hearing its DMs after a backend restart

[#11308](https://github.com/macro-inc/macro/pull/11308), merged 2026-11-20.

## Symptom

An agent stopped receiving DMs after a backend restart even though its process remained running.

## Root cause

The generated SSE retry loop exited on a clean server close. The process-local replay buffer also could not recover events lost across a restart.

## Fix

Treat a server-ended stream as retryable in the SSE generator patch and expose reconnect and resume hooks in `packages/sdk/src/events/receiver.ts`. On reconnect, catch up from history and deduplicate by message ID in the muppet chat source.

## How it was found

_not recorded_

## Prevention

`packages/sdk/tests/events.test.ts` and `packages/muppet/utilities/macro/chat/test/incoming.test.ts` cover stream recovery and history catch-up.

## Prior art

- [#11298](https://github.com/macro-inc/macro/pull/11298): Addressed event-stream termination for a caller-requested abort.
