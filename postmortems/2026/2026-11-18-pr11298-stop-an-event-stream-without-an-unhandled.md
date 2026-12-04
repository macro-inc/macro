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
source: backfilled
---

# fix(sdk): stop an event stream without an unhandled AbortError

[#11298](https://github.com/macro-inc/macro/pull/11298), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

Stopping an SSE stream from `macro.events.listen()` left an unhandled promise rejection, and Bun prints each one as a full `DOMException`. An agent teammate reopens its call-event stream every minute (the SDK can't tell it when a stream has gone quiet), so an idle agent's journal gets an AbortError dump every ~61 s, which buries real errors.

Root cause, in the generated client (`generated/*/core/serverSentEvents.gen.ts`): the abort handler calls `reader.cancel()` inside a synchronous `try`. On an aborted fetch the body has already errored, so `cancel()` returns a promise that rejects with the AbortError, and nothing handles it. `listen()`'s own consumer already treats an aborted stream as a normal stop; this one promise escaped.

## Fix

- `apps/web/patches/hey-api-openapi-ts-0.99.0.patch` (root `patchedDependencies`): the template's abort handler adds `.catch(() => {})` to `reader.cancel()`. Real failures are unchanged: they still go through `onSseError` and the retry loop.
- Regenerated the SDK clients with `bun run generate`. Only the 14 `serverSentEvents.gen.ts` files change.
- `tests/events.test.ts`: stops a live stream (real `Bun.serve`) after it has been idle, and asserts no rejection goes unhandled. It fails before the patch with the same AbortError the agent logs.
- `packages/sdk/AGENTS.md`: a fix to the generated runtime is a generator patch plus a regeneration, never an edit to `generated/`.

An agent picks this up from the SDK in its computer's image. The starter-agent template doesn't change, so no template/image skew.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/sdk/tests/events.test.ts`

## Prior art

_not recorded_
