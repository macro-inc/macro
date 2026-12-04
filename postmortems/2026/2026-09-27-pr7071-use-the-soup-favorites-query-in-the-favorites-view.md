---
pr: 7071
title: "fix(email): use the Soup favorites query in the Favorites view"
date: 2026-09-27
area: "email"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/queries/email-query.test.ts"
  - "apps/web/src/features/email-view/queries/email-query.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(email): use the Soup favorites query in the Favorites view

[#7071](https://github.com/macro-inc/macro/pull/7071), merged 2026-09-27.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The email Favorites view now requests emails with Soup’s stable favorites filter instead of rebuilding an OR tree of favorited thread IDs. Unfavoriting no longer changes the list query key or sends the view through an empty loading state.

Stacked on #7070; merge that first. With `enable-graphql-soup` enabled, the existing transport selection sends `favoritesOnly: true` through GraphQL. With the flag disabled it sends `favorites_only: true` through REST. Inbox, read, tag, and admission filters remain composed into the Soup query. Normal browsing no longer waits for or fails with the separate favorites-list request; the row’s Soup favorite field handles optimistic removal and rollback. Text search continues using its existing favorites ID scope because it calls the separate search service.

Regression coverage verifies stable query arguments, rendering while favorite metadata is pending or failed, removal of only the changed row, rollback, and no loading transition. Updated the email agent guide.

Validation: 95 focused frontend tests passed across the stacked changes; TypeScript check and `just check` passed. The local backend build passed. Browser verification was attempted with seeded local accounts, but the app remained blank after sign-in with GraphQL both enabled and disabled (initial credential-refresh errors), so the live favorite/unfavorite interaction could not be verified. No end-to-end browser pass is claimed.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/queries/email-query.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`

## Prior art

_not recorded_
