---
pr: 8296
title: "fix(drive): open public links without account services"
date: 2026-10-19
area: "drive"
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
  - "apps/web/src/lib/service-clients/service-connection/websocket.ts"
  - "apps/web/src/lib/service-clients/service-storage/websocket.ts"
  - "apps/web/src/lib/service-clients/session-websocket-telemetry.test.ts"
  - "apps/web/src/lib/service-clients/session-websocket-telemetry.ts"
  - "apps/web/src/routes/Root.tsx"
  - "docs/agent-guide/documents.md"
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

# fix(drive): open public links without account services

[#8296](https://github.com/macro-inc/macro/pull/8296), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

Public document links stopped at the authenticated Drive workspace. Signed-out visitors also started account-only requests and WebSockets, causing authentication errors and broken comment controls.

## Fix

- Render shared document details without mounting private Drive sources; show sign-in controls for anonymous Drive list routes.
- Gate account queries, comments, suggestions, and account sockets on confirmed authentication while preserving cross-tab sign-in.
- Support deferred WebSocket startup, safe pre-connection getters, and fresh credentials after session replacement, including closure inside URL-resolution listeners.
- Add linked session activation, URL-resolution, handshake, retry, and closure spans. Hash user identifiers and exclude credential URLs and raw errors.
- Merge current `main` without rewriting the PR's review history, preserving both sets of authentication guidance.
- Update the document interaction guide, observability guide, web agent guidance, and collaboration README.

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
- `apps/web/src/lib/queries/auth/user-info-gate.test.tsx`
- `apps/web/src/lib/queries/email/link-selection.test.tsx`
- `apps/web/src/lib/queries/email/link.test.tsx`
- `apps/web/src/lib/queries/favorites/favorites.test.tsx`
- `apps/web/src/lib/queries/favorites/graphql.test.tsx`
- `apps/web/src/lib/queries/history/tests/cache-refresh.test.tsx`

## Prior art

_not recorded_
