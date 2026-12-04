---
pr: 12749
title: "fix(email): show mail that arrived while realtime updates were down"
date: 2026-12-01
area: "email"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/email-view/AGENTS.md"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/graphql/mail-list-revalidation.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup-websocket.ts"
  - "apps/web/src/lib/urql-solid/create-urql-infinite-query.test.tsx"
  - "apps/web/src/lib/urql-solid/infinite-query-observer.ts"
  - "apps/web/src/lib/urql-solid/types.ts"
  - "docs/agent-guide/email.md"
severity: user-facing
source: enriched
---

# fix(email): show mail that arrived while realtime updates were down

[#12749](https://github.com/macro-inc/macro/pull/12749), merged 2026-12-01.

## Symptom

Mail received while realtime updates were disconnected could stay missing from open lists after reconnect, despite an unread notification dot.

## Root cause

Missed pushes were never written to the local cache, and reconnect only re-read attachment-filtered lists.

## Fix

`graphql-soup-websocket.ts` starts a catch-up pass for active mail lists after reconnect or subscription reattachment. The infinite-query observer reads the first page and repairs later loaded pages when their boundaries have changed.

## How it was found

A local Gmail emulator run delivered mail during a broken socket and observed that open lists did not recover after reconnect.

## Prevention

`apps/web/src/lib/queries/soup/graphql/active-queries.test.ts`, `items.test.ts`, `graphql-soup-websocket.test.ts`, and `apps/web/src/lib/urql-solid/create-urql-infinite-query.test.tsx` cover catch-up and page refetch behavior.

## Prior art

- [#12036](https://github.com/macro-inc/macro/pull/12036): Added the earlier attachment-filtered query path.
