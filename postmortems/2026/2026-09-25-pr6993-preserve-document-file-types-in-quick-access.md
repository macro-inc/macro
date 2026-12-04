---
pr: 6993
title: "fix(web): preserve document file types in quick access"
date: 2026-09-25
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/lib/queries/history/graphql.ts"
  - "apps/web/src/lib/queries/history/tests/graphql.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/history.graphql"
severity: user-facing
source: enriched
---

# fix(web): preserve document file types in quick access

[#6993](https://github.com/macro-inc/macro/pull/6993), merged 2026-09-25.

## Symptom

Quick-access results could lose a document's file type, affecting its navigation and icon.

## Root cause

The GraphQL quick-access fragment omitted `fileType`, and `historyItemFromSearchDocument` inferred it only for Markdown.

## Fix

`history.graphql` requests the file type and `apps/web/src/lib/queries/history/graphql.ts` preserves it in the history item. The Markdown fallback still handles records without that field.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/history/tests/graphql.test.ts` checks that a cached PDF quick-access result retains its file type.

## Prior art

- [#5208](https://github.com/macro-inc/macro/pull/5208): Moved quick access onto the GraphQL history cache.
