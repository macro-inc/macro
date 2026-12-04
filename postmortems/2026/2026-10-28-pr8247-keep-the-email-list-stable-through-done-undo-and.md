---
pr: 8247
title: "fix(email): keep the email list stable through Done, Undo and new mail"
date: 2026-10-28
area: "email"
crates:
  - "web"
paths:
  - ".agents/rules/web/data.md"
  - "apps/web/docs/local-predicate-pagination-plan.md"
  - "apps/web/src/features/email-view/components/EmailList.tsx"
  - "apps/web/src/features/email-view/primitives/scroll-anchor.test.ts"
  - "apps/web/src/features/email-view/primitives/scroll-anchor.ts"
  - "apps/web/src/features/email-view/queries/email-results.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.test.ts"
  - "apps/web/src/features/email-view/queries/use-email-query.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.test.ts"
  - "apps/web/src/features/home/queries/use-home-unread-query.ts"
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.test.ts"
  - "apps/web/src/features/next-soup/actions/graphql-done-operation.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-notifications-read-action.ts"
  - "apps/web/src/features/notifications/index.ts"
  - "apps/web/src/features/notifications/notification-helpers.ts"
  - "apps/web/src/features/notifications/tests/notification-source.test.ts"
  - "apps/web/src/features/soup/collection/rows.test.ts"
  - "apps/web/src/features/soup/collection/rows.ts"
  - "apps/web/src/lib/graphql-cache/protocol.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts"
  - "apps/web/src/lib/graphql-cache/worker/coordinator-protocol.ts"
  - "apps/web/src/lib/queries/channel/unread-presence.test.ts"
  - "apps/web/src/lib/queries/channel/unread-presence.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.test.ts"
  - "apps/web/src/lib/queries/email/graphql/draft.ts"
  - "apps/web/src/lib/queries/email/integration.test.ts"
  - "apps/web/src/lib/queries/email/integration.ts"
  - "apps/web/src/lib/queries/email/read-state-graphql.test.tsx"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/queries/notification/entity-mutations.ts"
  - "apps/web/src/lib/queries/notification/graphql/user-notifications.ts"
  - "apps/web/src/lib/queries/notification/revalidation.ts"
  - "apps/web/src/lib/queries/notification/state-cache.ts"
  - "apps/web/src/lib/queries/notification/tests/graphql-revalidation.test.ts"
  - "apps/web/src/lib/queries/notification/tests/state-cache.test.ts"
  - "apps/web/src/lib/queries/reminders/email-followup-query.test.ts"
  - "apps/web/src/lib/queries/reminders/email-followup.test.ts"
  - "apps/web/src/lib/queries/reminders/email-refresh.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/create-soup-live-query.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/items.transport-refetch.test.ts"
  - "apps/web/src/lib/queries/soup/items.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-notification-revalidation.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-soup.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-update-notifications.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/generated/graphql.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql/notification-state-cache-write.graphql"
  - "docs/agent-guide/channels.md"
  - "docs/agent-guide/email.md"
  - "docs/agent-guide/soup-live-updates.md"
severity: user-facing
source: backfilled
---

# fix(email): keep the email list stable through Done, Undo and new mail

[#8247](https://github.com/macro-inc/macro/pull/8247), merged 2026-10-28.

## Symptom

_not recorded_

## Root cause

The email list flickered, jumped and lost its place around Done and new mail:
- rows briefly reappeared or moved to the wrong date group;
- the list collapsed back to its first page;
- the scroll position jumped when mail arrived;
- the cursor and reading pane lost a thread that moved to another date.

Every write also read the lists again. Measured on a seeded inbox against current main:

| Action | List and notification queries after the write, main | This PR |
| --- | --- | --- |
| Done (`e`) | 15 (11 `Soup`, 4 `ChannelUnreadPresence`) | 0 |
| Undo (`cmd+z`) | 5 | 0 |
| Opening a thread (marks it seen) | 7 (6 `Soup`, 1 `ChannelUnreadPresence`) | 0 |

The normalized cache already had each change through the optimistic write and the returned records. The refetches only cost requests. Since they read a replica that can lag the write, they could also bring back the read or archive state the user had just changed.

## Fix

```
before  write ─► optimistic cache write ─► lists re-evaluate from the cache
              └► commit ─► read every loaded page again (replica) ─► rows swap, can revert

after   write ─► optimistic cache write ─► lists re-evaluate from the cache
              └► commit ─► returned records into the cache, no list query

new mail ─► SoupUpdates push ─► record ─► Mail page re-read through its last loaded row (#8909)
                                        └► rows above the viewport: scroll offset compensated
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/primitives/scroll-anchor.test.ts`
- `apps/web/src/features/email-view/queries/use-email-query.test.ts`
- `apps/web/src/features/home/queries/use-home-unread-query.test.ts`
- `apps/web/src/features/next-soup/actions/graphql-done-operation.test.ts`
- `apps/web/src/features/next-soup/actions/make-mark-done-action.pending.test.tsx`
- `apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts`
- `apps/web/src/features/notifications/tests/notification-source.test.ts`
- `apps/web/src/features/soup/collection/rows.test.ts`
- `apps/web/src/lib/graphql-cache/worker/coordinator-protocol.test.ts`
- `apps/web/src/lib/queries/channel/unread-presence.test.ts`
- `apps/web/src/lib/queries/email/graphql/draft.test.ts`
- `apps/web/src/lib/queries/email/integration.test.ts`
- `apps/web/src/lib/queries/email/read-state-graphql.test.tsx`
- `apps/web/src/lib/queries/notification/tests/graphql-revalidation.test.ts`
- `apps/web/src/lib/queries/notification/tests/state-cache.test.ts`
- `apps/web/src/lib/queries/reminders/email-followup-query.test.ts`
- `apps/web/src/lib/queries/reminders/email-followup.test.ts`
- `apps/web/src/lib/queries/soup/graphql/active-queries.test.ts`
- `apps/web/src/lib/queries/soup/graphql/items.test.ts`
- `apps/web/src/lib/queries/soup/items.transport-refetch.test.ts`

## Prior art

_not recorded_
