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
source: enriched
---

# fix(graphql): preserve shared operation documents

[#9131](https://github.com/macro-inc/macro/pull/9131), merged 2026-10-29.

## Symptom

A later GraphQL request or cache lookup could use an operation name absent from its serialized query.

## Root cause

In `lib/urql-solid/create-base-query.ts`, deep reconciliation mutated shared operation documents while cached query text still described the original document.

## Fix

Reconcile result data only and replace changed operation metadata. Batch publication so consumers see data and loading flags together.

## How it was found

_not recorded_

## Prevention

Add ownership and settled-state cases in `create-urql-query.test.tsx` and add desktop and iPhone browser coverage in `browser-test/documents.browser.e2e.ts`.

## Prior art

None found.
