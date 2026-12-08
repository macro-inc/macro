---
pr: 11137
title: "fix(sdk): seed list handles with the fields their listing returned"
date: 2026-11-18
area: "sdk"
crates:
  - "sdk"
paths:
  - "packages/sdk/AGENTS.md"
  - "packages/sdk/src/entities/channels/channel.ts"
  - "packages/sdk/src/entities/channels/namespace.ts"
  - "packages/sdk/src/entities/documents/document.ts"
  - "packages/sdk/src/entities/email/namespace.ts"
  - "packages/sdk/src/entities/email/thread.ts"
  - "packages/sdk/src/entities/entity.ts"
  - "packages/sdk/src/utils/lazy.ts"
  - "packages/sdk/tests/lazy.test.ts"
  - "packages/sdk/tests/seeded-handles.test.ts"
severity: user-facing
source: enriched
---

# fix(sdk): seed list handles with the fields their listing returned

[#11137](https://github.com/macro-inc/macro/pull/11137), merged 2026-11-18.

## Symptom

SDK loops over listed items could issue hundreds of serial detail requests and time out even when the list already carried the requested fields.

## Root cause

Listing methods constructed bare lazy handles and discarded the returned metadata.

## Fix

Seed compatible fields using `withListed` from the channel, document, and email listing constructors. Read those fields without a detail fetch and discard the seed on a write or a full load.

## How it was found

Sampled executions made hundreds of channel detail requests and hit the 30-second timeout.

## Prevention

The SDK tests `seeded-handles.test.ts` and `lazy.test.ts` cover seeded reads and fallback fetching.

## Prior art

None found.
