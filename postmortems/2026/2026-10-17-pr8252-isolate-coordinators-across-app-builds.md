---
pr: 8252
title: "fix(cache): isolate coordinators across app builds"
date: 2026-10-17
area: "cache"
crates:
  - "web"
paths:
  - "apps/web/docs/graphql-normalized-cache-plan.md"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-tab.ts"
  - "apps/web/src/lib/graphql-cache/worker/browser-test/production-takeover-harness.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-takeover.ts"
severity: user-facing
source: backfilled
---

# fix(cache): isolate coordinators across app builds

[#8252](https://github.com/macro-inc/macro/pull/8252), merged 2026-10-17.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

- Include the frontend build timestamp in the SharedWorker coordinator identity, using the same timestamp sent during tab registration. Tabs running the same build continue sharing one coordinator and cache engine.
- Keep the account scope and database identity stable so the existing newer-build takeover opens the persisted database with the matching engine and schema. The existing ownership lock prevents different builds from owning the database concurrently.
- Exercise the default worker factory in the browser takeover regression, including identical coordinator assets across builds, preserved data, and rejection of older builds.
- Update the cache lifecycle documentation to describe explicit isolation between builds.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/graphql-cache/worker/browser-test/coordinator.browser.e2e.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-tab.ts`
- `apps/web/src/lib/graphql-cache/worker/browser-test/production-takeover-harness.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-page-adapter.test.ts`

## Prior art

_not recorded_
