---
pr: 9131
title: "fix(graphql): preserve shared operation documents"
date: 2026-10-29
area: "graphql"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/lib/urql-solid/browser-test/documents.browser.e2e.ts"
  - "apps/web/src/lib/urql-solid/browser-test/harness.tsx"
  - "apps/web/src/lib/urql-solid/browser-test/index.html"
  - "apps/web/src/lib/urql-solid/browser-test/playwright.config.ts"
  - "apps/web/src/lib/urql-solid/browser-test/vite.config.ts"
  - "apps/web/src/lib/urql-solid/create-base-query.ts"
  - "apps/web/src/lib/urql-solid/create-urql-query.test.tsx"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(graphql): preserve shared operation documents

[#9131](https://github.com/macro-inc/macro/pull/9131), merged 2026-10-29.

## Symptom

_not recorded_

## Root cause

Deep result reconciliation can mutate shared GraphQL operation documents while cached query text retains its earlier contents. Later requests and cache lookups can then use an operation name that does not exist in their serialized document.

## Fix

Publish data and metadata in one batch so effects observe current data and loading flags together. Reconcile result data only. Replace changed operation metadata so shared documents and cached request identities remain consistent.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/urql-solid/browser-test/documents.browser.e2e.ts`
- `apps/web/src/lib/urql-solid/browser-test/harness.tsx`
- `apps/web/src/lib/urql-solid/browser-test/index.html`
- `apps/web/src/lib/urql-solid/browser-test/playwright.config.ts`
- `apps/web/src/lib/urql-solid/browser-test/vite.config.ts`
- `apps/web/src/lib/urql-solid/create-urql-query.test.tsx`

## Prior art

_not recorded_
