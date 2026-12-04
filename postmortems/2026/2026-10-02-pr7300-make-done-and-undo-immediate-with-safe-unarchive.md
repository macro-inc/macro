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
source: backfilled
---

# fix(soup): make Done and Undo immediate with safe unarchive

[#7300](https://github.com/macro-inc/macro/pull/7300), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Follow up #7236 to make Soup Done/Undo state immediate and safe:

- Project Done/Undo into flat and grouped GraphQL lists: hide rows in active views, update Email All's indicator immediately, and restore previously admitted rows without waiting for the reversal response.
- Retain pending intent until the write settles and mounted cache readers acknowledge it. Preserve newer actions/activity and keep cleanup independent of failed or hung refreshes.
- Keep draggable payloads reactive when stable rows are renamed, without repeating registration/layout reads.
- Validate GraphQL email unarchive eligibility from received-message history, not an inbox-sorting timestamp that can disappear after archive. Preserve sent-only/draft restrictions and self-addressed mail support.
- Preserve main's cached/offline grouped-mail fallback and revision tracking.

## How it was found

_not recorded_

## Prevention

On the local rebased branch:

- **1,003 frontend tests pass**, including GraphQL/REST transport parity, header eligibility, mixed committed/queued/rejected selections, grouped cache/network projections, viewer/session changes, and late callbacks.
- TypeScript (`NODE_OPTIONS=--max-old-space-size=8192 bun run type-check`) and `just check` pass.
- Browser verification against the dev backend used intercepted mutations: both selected rows updated immediately; the rejected row returned to Done while the accepted row stayed restored; notification lookup targeted only the accepted thread; feedback reported `Marked 1 of 2 items as not done. 1 could not be restored.` Server data was unchanged.
- The initial backend verification passed **454 email tests** with `--features outbound`; cloud-storage CI also passed on `131a5a26` after the main rebase. The latest follow-up is frontend-only.
- Header browser verification confirmed an archived thread with a null inbox timestamp offers Mark Not Done, sends the GraphQL unarchive, and performs no subsequent REST Soup reads. Writes were intercepted and server state was unchanged.

Home's recent-activity inclusion rules are unchanged. No database migrations are added by this PR.

## Prior art

_not recorded_
