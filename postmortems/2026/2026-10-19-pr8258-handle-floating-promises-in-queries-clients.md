---
pr: 8258
title: "fix(web): handle floating promises in queries, clients, router and tooling"
date: 2026-10-19
area: "web"
crates:
  - "web"
paths:
  - "apps/web/scripts/git-check.ts"
  - "apps/web/scripts/preview/get-or-create-id.ts"
  - "apps/web/scripts/preview/post-comment.ts"
  - "apps/web/scripts/write-bundle-manifest.test.mjs"
  - "apps/web/src/index.tsx"
  - "apps/web/src/lib/analytics/posthog.tsx"
  - "apps/web/src/lib/graphql-cache/exchange/inspection.test.ts"
  - "apps/web/src/lib/queries/agent-session/mention-batcher.ts"
  - "apps/web/src/lib/queries/auth/github-link.ts"
  - "apps/web/src/lib/queries/bots/profiles.ts"
  - "apps/web/src/lib/queries/calendar/mention-preview.ts"
  - "apps/web/src/lib/queries/calendar/sync.ts"
  - "apps/web/src/lib/queries/call/call.ts"
  - "apps/web/src/lib/queries/channel/activity.ts"
  - "apps/web/src/lib/queries/channel/channel-attachments.ts"
  - "apps/web/src/lib/queries/channel/participants.ts"
  - "apps/web/src/lib/queries/chat.ts"
  - "apps/web/src/lib/queries/email/backfill.ts"
  - "apps/web/src/lib/queries/email/link.ts"
  - "apps/web/src/lib/queries/email/thread.ts"
  - "apps/web/src/lib/queries/gtm-invite/links.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/messages/mutations.ts"
  - "apps/web/src/lib/queries/messages/thread-replies.ts"
  - "apps/web/src/lib/queries/messages/timeline.ts"
  - "apps/web/src/lib/queries/notification/user-notifications.ts"
  - "apps/web/src/lib/queries/preview/dataloader.ts"
  - "apps/web/src/lib/queries/preview/preview.ts"
  - "apps/web/src/lib/queries/preview/tests/preview.test.ts"
  - "apps/web/src/lib/queries/preview/wakeup.ts"
  - "apps/web/src/lib/queries/properties/definitions.ts"
  - "apps/web/src/lib/queries/properties/options.ts"
  - "apps/web/src/lib/queries/properties/tags.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/grouped-operations.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.cancellation.test.ts"
  - "apps/web/src/lib/queries/soup/normalized-cache/operations.ts"
  - "apps/web/src/lib/queries/storage/projects.ts"
  - "apps/web/src/lib/queries/storage/task-duplicates.ts"
  - "apps/web/src/lib/queries/sync/use-query-sync.ts"
  - "apps/web/src/lib/queries/team/invitations.ts"
  - "apps/web/src/lib/queries/team/invites.ts"
  - "apps/web/src/lib/queries/team/members.ts"
  - "apps/web/src/lib/queries/team/teams.ts"
  - "apps/web/src/lib/service-clients/service-agent-harness/client.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/refetchResources.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/upload.ts"
  - "apps/web/src/lib/service-clients/service-storage/util/websocketPromiseChain.ts"
  - "apps/web/src/lib/split-router/history/solid-router.ts"
  - "apps/web/src/lib/split-router/router/runner.ts"
  - "apps/web/src/lib/split-router/tests/history.test.ts"
  - "apps/web/src/lib/split-router/tests/router.test.ts"
  - "apps/web/src/lib/split-router/tests/solid.test.tsx"
  - "apps/web/src/lib/tauri/TauriProvider.tsx"
  - "apps/web/src/lib/tauri/navigation.ts"
  - "apps/web/src/lib/utils/handleFileUpload.ts"
  - "apps/web/src/lib/workers/folder-upload/zip-worker.js"
  - "apps/web/src/routes/Root.tsx"
  - "apps/web/tests/native/android/smoke.mjs"
  - "apps/web/vite.base.ts"
severity: user-facing
source: backfilled
---

# fix(web): handle floating promises in queries, clients, router and tooling

[#8258](https://github.com/macro-inc/macro/pull/8258), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

`apps/web` has 593 `typescript/no-floating-promises` violations, and each dropped rejection becomes an unhandled rejection. We're fixing them rather than suppressing them, then turning the rule on as an error. This PR is 2 of 4, after #8257; the lint-enabling PR merges last.

This PR fixes 212 violations in `src/lib/queries`, `src/lib/split-router`, `src/lib/service-clients`, `src/lib/utils`, `src/lib/tauri`, `src/lib/workers` and `src/lib/analytics`. It also covers `src/index.tsx`, `vite.base.ts` and the `scripts/` and `tests/` tooling (60 files).

## Fix

The decision order matches #8257:

1. `await` or `return` it.
2. Otherwise, a single `.catch` reporting through `Telemetry.error` or an existing toast.
3. `void` only when the promise can't reject.

Most of this PR is `void` on TanStack `invalidateQueries`, which attaches `.catch(noop)` internally unless `throwOnError` is set (checked in `query-core` 5.90.3). Most of the `await`s are in router tests.

Counts in this PR: `await` 87 (71 in tests), `return` 0, `.catch` 10, `void` 114, restructured 1.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/scripts/write-bundle-manifest.test.mjs`
- `apps/web/src/lib/graphql-cache/exchange/inspection.test.ts`
- `apps/web/src/lib/queries/preview/tests/preview.test.ts`
- `apps/web/src/lib/queries/soup/normalized-cache/operations.cancellation.test.ts`
- `apps/web/src/lib/service-clients/service-agent-harness/client.test.ts`
- `apps/web/src/lib/service-clients/service-storage/graphql-channel-list-updates.test.ts`
- `apps/web/src/lib/split-router/tests/history.test.ts`
- `apps/web/src/lib/split-router/tests/router.test.ts`
- `apps/web/src/lib/split-router/tests/solid.test.tsx`
- `apps/web/tests/native/android/smoke.mjs`

## Prior art

_not recorded_
