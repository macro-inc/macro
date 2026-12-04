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
source: backfilled
---

# fix(sdk,muppet): an agent keeps hearing its DMs after a backend restart

[#11308](https://github.com/macro-inc/macro/pull/11308), merged 2026-11-20.

## Symptom

_not recorded_

## Root cause

After the backend services restarted, an agent teammate stopped answering DMs and never recovered. Its process kept running, so nothing restarted it. Every deploy restarts those services, so every agent would go deaf after a deploy.

The restart ends the SSE event stream cleanly, and the generated SSE client retried only *failed* connections. On a clean end it left its loop, so `macro.events.listen()` went silent with no error. Reconnecting alone isn't enough. The server replays missed events (`Last-Event-ID` with `resume=true`) only from a short window kept by the same process, so after a deploy whatever was posted during the gap has to be read from history.

## Fix

```
server restart ─▶ stream ends cleanly
  SDK (template patch): not aborted ⇒ treat as a failed connection ⇒ backoff ⇒ reconnect
      backoff restarts only once an event arrives, so a stream that ends at once backs off
  listen({ onDrop, onOpen }): onDrop once per drop (not per failed attempt), onOpen on every open
      optional resume: replay the server's short window from the last id (onEventId reports ids)
  muppet chat: on a reopen after a drop ⇒ read the channels' history from a minute before the newest delivered
      ⇒ deliver unseen messages and thread replies, oldest first, once each
      one bad channel, thread or message is skipped and reported; a failed pass is retried
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/muppet/utilities/macro/chat/test/incoming.test.ts`
- `packages/sdk/tests/events.test.ts`

## Prior art

_not recorded_
