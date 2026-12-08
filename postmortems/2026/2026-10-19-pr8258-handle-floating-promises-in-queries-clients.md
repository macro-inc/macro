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
source: enriched
---

# fix(web): handle floating promises in queries, clients, router and tooling

[#8258](https://github.com/macro-inc/macro/pull/8258), merged 2026-10-19.

## Symptom

The web lint inventory found 212 floating promises in queries, clients, router code, and related tooling.

## Root cause

Various call sites discarded promise results without handling possible rejections, including the startup invocation of `main`.

## Fix

`apps/web/src/index.tsx` reports startup failures through telemetry. Other call sites await completion, handle rejections, or explicitly discard calls that handle rejection internally, including TanStack invalidations. `split-router/router/runner.ts` also updates how it tracks in-flight navigations.

## How it was found

A `typescript/no-floating-promises` lint inventory identified the affected call sites.

## Prevention

No new regression test added.

## Prior art

- [#8257](https://github.com/macro-inc/macro/pull/8257): First part of the same floating-promise cleanup.
