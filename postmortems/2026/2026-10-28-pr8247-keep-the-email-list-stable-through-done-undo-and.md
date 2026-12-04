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
source: enriched
---

# fix(email): keep the email list stable through Done, Undo and new mail

[#8247](https://github.com/macro-inc/macro/pull/8247), merged 2026-10-28.

## Symptom

The email list could flicker, lose loaded pages, or jump when marking a thread Done, undoing, or receiving mail.

## Root cause

Mutations refetched cached list pages from a replica that could still return pre-write state. List changes above the viewport also lacked scroll compensation.

## Fix

Use optimistic writes and returned records to update cache-maintained GraphQL lists, and refetch only where the cache cannot maintain results. Keep server paging caught up to the local list and restore the scroll anchor when rows move.

## How it was found

A seeded inbox showed 15 list and notification requests after Done and five after Undo.

## Prevention

Add coverage in `email-view/primitives/scroll-anchor.test.ts`, `email-view/queries/use-email-query.test.ts`, and `next-soup/actions/graphql-done-operation.test.ts`, with cache revalidation tests.

## Prior art

- [#8165](https://github.com/macro-inc/macro/pull/8165): Earlier fix for Signal rows flickering after marking them Done.
- [#7300](https://github.com/macro-inc/macro/pull/7300): Earlier change to optimistic Done and Undo behavior.
