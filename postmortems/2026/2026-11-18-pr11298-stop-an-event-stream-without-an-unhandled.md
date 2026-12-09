---
pr: 11298
title: "fix(sdk): stop an event stream without an unhandled AbortError"
date: 2026-11-18
area: "sdk"
crates:
  - "sdk"
  - "web"
paths:
  - "apps/web/patches/hey-api-openapi-ts-0.99.0.patch"
  - "bun.lock"
  - "nix-support/node_modules-hashes.json"
  - "package.json"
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
  - "packages/sdk/tests/events.test.ts"
severity: user-facing
source: enriched
---

# fix(sdk): stop an event stream without an unhandled AbortError

[#11298](https://github.com/macro-inc/macro/pull/11298), merged 2026-11-18.

## Symptom

Stopping an SDK event stream could log an unhandled AbortError. Periodic stream reopening repeatedly added those errors to the agent journal.

## Root cause

The generated client's abort handler wrapped `reader.cancel()` in a synchronous catch without handling its asynchronous rejection.

## Fix

`apps/web/patches/hey-api-openapi-ts-0.99.0.patch` handles rejection when cancelling an already-errored stream. The SDK uses the regenerated SSE runtime.

## How it was found

The agent journal showed a full AbortError on roughly every stream reopen.

## Prevention

`packages/sdk/tests/events.test.ts` adds stream-abort regression coverage.

## Prior art

None found.
