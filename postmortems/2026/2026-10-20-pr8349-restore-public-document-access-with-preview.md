---
pr: 8349
title: "fix(auth): restore public document access with preview session discovery"
date: 2026-10-20
area: "auth"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/AppProviders.tsx"
  - "apps/web/src/features/activity/use-entity-activity-flag.ts"
  - "apps/web/src/features/block-md/component/DocumentDiscussion.test.tsx"
  - "apps/web/src/features/block-md/component/DocumentDiscussion.tsx"
  - "apps/web/src/features/block-md/component/MarkdownEditor.tsx"
  - "apps/web/src/features/channel/Input/tests/input-slots.test.tsx"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/context/drive-context.tsx"
  - "apps/web/src/features/drive-view/drive-view.tsx"
  - "apps/web/src/features/drive-view/route-views.test.tsx"
  - "apps/web/src/features/drive-view/route-views.tsx"
  - "apps/web/src/features/drive-view/views/signed-out-drive-workspace.test.tsx"
  - "apps/web/src/features/drive-view/views/signed-out-drive-workspace.tsx"
  - "apps/web/src/features/meetings/queries/meeting-teammates.test.ts"
  - "apps/web/src/features/notifications/notification-source.ts"
  - "apps/web/src/features/notifications/tests/notification-source-auth.test.ts"
  - "apps/web/src/lib/core/auth/session-websockets.test.ts"
  - "apps/web/src/lib/core/auth/session-websockets.ts"
  - "apps/web/src/lib/core/component/AI/signal/globalAttachments.test.ts"
  - "apps/web/src/lib/core/component/AI/signal/globalAttachments.tsx"
  - "apps/web/src/lib/core/component/TopBar/shareModal.test.tsx"
  - "apps/web/src/lib/core/context/channels.test.tsx"
  - "apps/web/src/lib/core/context/channels.ts"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessProvider.test.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessProvider.tsx"
  - "apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts"
  - "apps/web/src/lib/core/context/user-info-gate.test.ts"
  - "apps/web/src/lib/core/context/user-info-gate.ts"
  - "apps/web/src/lib/core/internal/BlockLoader.test.tsx"
  - "apps/web/src/lib/core/internal/BlockLoader.tsx"
  - "apps/web/src/lib/queries/auth/preview-user-info.test.tsx"
  - "apps/web/src/lib/queries/auth/user-info-gate.test.tsx"
  - "apps/web/src/lib/queries/auth/user-info.ts"
  - "apps/web/src/lib/queries/channel/activity.ts"
  - "apps/web/src/lib/queries/channel/channels.ts"
  - "apps/web/src/lib/queries/contacts/contacts.ts"
  - "apps/web/src/lib/queries/email/link-selection.test.tsx"
  - "apps/web/src/lib/queries/email/link.test.tsx"
  - "apps/web/src/lib/queries/email/link.ts"
  - "apps/web/src/lib/queries/favorites/favorites.test.tsx"
  - "apps/web/src/lib/queries/favorites/favorites.ts"
  - "apps/web/src/lib/queries/favorites/graphql.test.tsx"
  - "apps/web/src/lib/queries/favorites/graphql.ts"
  - "apps/web/src/lib/queries/history/history.ts"
  - "apps/web/src/lib/queries/history/tests/cache-refresh.test.tsx"
  - "apps/web/src/lib/queries/notification/unsubscribes.ts"
  - "apps/web/src/lib/queries/properties/definitions.ts"
  - "apps/web/src/lib/queries/storage/attachment-references.ts"
  - "apps/web/src/lib/queries/storage/documentLoad/sync-document-context.test.ts"
  - "apps/web/src/lib/queries/storage/instructions-md.ts"
  - "apps/web/src/lib/queries/team/teams.ts"
  - "apps/web/src/lib/service-clients/service-connection/README.md"
  - "apps/web/src/lib/service-clients/service-connection/stream-events.test.ts"
  - "apps/web/src/lib/service-clients/service-connection/stream-events.ts"
  - "apps/web/src/lib/service-clients/service-connection/websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/websocket.ts"
  - "apps/web/src/lib/service-clients/session-websocket-telemetry.test.ts"
  - "apps/web/src/lib/service-clients/session-websocket-telemetry.ts"
  - "apps/web/src/routes/Root.tsx"
  - "docs/agent-guide/documents.md"
  - "docs/agent-guide/login.md"
  - "docs/agent-guide/notifications.md"
  - "docs/agent-guide/observability.md"
  - "packages/collaboration/README.md"
  - "packages/collaboration/src/websocket/core/websocket-builder.ts"
  - "packages/collaboration/src/websocket/core/websocket-options.ts"
  - "packages/collaboration/src/websocket/core/websocket.ts"
  - "packages/collaboration/src/websocket/tests/websocket-auto-connect.test.ts"
  - "packages/collaboration/src/websocket/tests/websocket-test-utils.ts"
severity: user-facing
source: backfilled
---

# fix(auth): restore public document access with preview session discovery

[#8349](https://github.com/macro-inc/macro/pull/8349), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Why:
The login hint is host-only, while preview authentication uses shared HttpOnly dev cookies. Requiring that hint disabled every identity check on a fresh preview after #8296, prompting its revert in #8333.

What:
Restore the public viewer and authenticated account-service gates from #8296. Probe identity on preview origins without treating the hostname as authentication. Cover missing hints and rejected sessions, and document the preview verification flow.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-md/component/DocumentDiscussion.test.tsx`
- `apps/web/src/features/channel/Input/tests/input-slots.test.tsx`
- `apps/web/src/features/drive-view/route-views.test.tsx`
- `apps/web/src/features/drive-view/views/signed-out-drive-workspace.test.tsx`
- `apps/web/src/features/meetings/queries/meeting-teammates.test.ts`
- `apps/web/src/features/notifications/tests/notification-source-auth.test.ts`
- `apps/web/src/lib/core/auth/session-websockets.test.ts`
- `apps/web/src/lib/core/component/AI/signal/globalAttachments.test.ts`
- `apps/web/src/lib/core/component/TopBar/shareModal.test.tsx`
- `apps/web/src/lib/core/context/channels.test.tsx`
- `apps/web/src/lib/core/context/quickAccess/QuickAccessProvider.test.tsx`
- `apps/web/src/lib/core/context/quickAccess/QuickAccessSource.test.ts`
- `apps/web/src/lib/core/context/user-info-gate.test.ts`
- `apps/web/src/lib/core/internal/BlockLoader.test.tsx`
- `apps/web/src/lib/queries/auth/preview-user-info.test.tsx`
- `apps/web/src/lib/queries/auth/user-info-gate.test.tsx`
- `apps/web/src/lib/queries/email/link-selection.test.tsx`
- `apps/web/src/lib/queries/email/link.test.tsx`
- `apps/web/src/lib/queries/favorites/favorites.test.tsx`
- `apps/web/src/lib/queries/favorites/graphql.test.tsx`

## Prior art

_not recorded_
