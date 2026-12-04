---
pr: 7300
title: "fix(soup): make Done and Undo immediate with safe unarchive"
date: 2026-10-02
area: "soup"
crates:
  - "email"
  - "web"
paths:
  - "apps/web/src/features/block-agent/context/resolve-session-id.test.ts"
  - "apps/web/src/features/email-thread/thread-completion-adapter.test.ts"
  - "apps/web/src/features/email-thread/thread-completion-adapter.tsx"
  - "apps/web/src/features/entity/utils/draggable.test.tsx"
  - "apps/web/src/features/entity/utils/draggable.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-done-action.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts"
  - "apps/web/src/features/next-soup/actions/make-mark-not-done-action.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/notifications/notification-source.ts"
  - "apps/web/src/features/notifications/tests/notification-source.test.ts"
  - "apps/web/src/lib/core/auth/logout.test.ts"
  - "apps/web/src/lib/core/auth/logout.ts"
  - "apps/web/src/lib/queries/auth/user-info.test.ts"
  - "apps/web/src/lib/queries/auth/user-info.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.test.ts"
  - "apps/web/src/lib/queries/email/graphql/thread.ts"
  - "apps/web/src/lib/queries/email/integration.test.ts"
  - "apps/web/src/lib/queries/email/integration.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/active-queries.ts"
  - "apps/web/src/lib/queries/soup/graphql/ast.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/done-projection.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/done-projection.ts"
  - "apps/web/src/lib/queries/soup/graphql/done-session.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-items.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/grouped-items.ts"
  - "apps/web/src/lib/queries/soup/graphql/items.ts"
  - "apps/web/src/lib/queries/soup/graphql/keys.ts"
  - "apps/web/src/lib/queries/soup/graphql/optimistic-done.test.ts"
  - "apps/web/src/lib/queries/soup/graphql/optimistic-done.ts"
  - "apps/web/src/lib/queries/soup/grouped/graphql/create-graphql-grouped-soup-queries.test.ts"
  - "apps/web/src/lib/queries/soup/items.transport-refetch.test.ts"
  - "crates/email/fixtures/email_thread_unarchive.sql"
  - "crates/email/src/domain/service/thread_labels.rs"
  - "crates/email/src/outbound/email_pg_repo/test/thread_archive.rs"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: enriched
---

# fix(soup): make Done and Undo immediate with safe unarchive

[#7300](https://github.com/macro-inc/macro/pull/7300), merged 2026-10-02.

## Symptom

GraphQL Soup could show stale Done state or delay restoring an item after Undo. Email
unarchive could reject a thread after its inbox timestamp disappeared.

## Root cause

The mounted flat and grouped readers did not immediately project local Done intent, and
the unarchive preflight relied on the inbox sort timestamp.

## Fix

`apps/web/src/lib/queries/soup/graphql/` projects Done and Undo until the write settles
and readers acknowledge it.
`apps/web/src/features/next-soup/actions/make-mark-not-done-action.ts` isolates
per-thread outcomes, and the email repository validates unarchive against
received-message history.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/soup/graphql/done-projection.test.ts` and
`optimistic-done.test.ts` check projection and settlement.
`apps/web/src/features/next-soup/actions/make-mark-not-done-action.test.ts` covers
reversals, and `crates/email/src/outbound/email_pg_repo/test/thread_archive.rs` covers
archive eligibility.

## Prior art

- [#7236](https://github.com/macro-inc/macro/pull/7236): Precedes the changes to immediate Done and Undo projection.
- [#6909](https://github.com/macro-inc/macro/pull/6909): Also changes GraphQL email read and archive handling.
