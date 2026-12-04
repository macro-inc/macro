---
pr: 6898
title: "fix(web): route inbox previews by block target"
date: 2026-09-24
area: "web"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/PreviewPanel.test.tsx"
  - "apps/web/src/components/app/PreviewPanel.tsx"
  - "apps/web/src/components/app/createPreviewSelectionGuard.ts"
  - "apps/web/src/components/app/previewTarget.ts"
  - "apps/web/src/components/app/split-layout/split-router/app-middleware.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.ts"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/entity-detail/EntityDetail.tsx"
  - "apps/web/src/components/entity-detail/EntityDetailNavigationStack.tsx"
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
  - "apps/web/src/features/calendar-view/calendar-navigation.test.ts"
  - "apps/web/src/features/calendar-view/calendar-navigation.ts"
  - "apps/web/src/features/calendar-view/calendar-url.ts"
  - "apps/web/src/features/calendar-view/calendar-view.tsx"
  - "apps/web/src/features/calendar-view/components/Workspace.tsx"
  - "apps/web/src/features/calendar-view/route.test.ts"
  - "apps/web/src/features/calendar-view/route.tsx"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channels-view/channels-route.ts"
  - "apps/web/src/features/channels-view/channels-view-context.test.tsx"
  - "apps/web/src/features/channels-view/channels-view-context.tsx"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/channels-view/components/ChannelDetailView.tsx"
  - "apps/web/src/features/channels-view/route.tsx"
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/primitives/drive-route-state.ts"
  - "apps/web/src/features/drive-view/primitives/drive-route.ts"
  - "apps/web/src/features/drive-view/primitives/drive-search.ts"
  - "apps/web/src/features/inbox-view/components/HomeReturnBreadcrumb.tsx"
  - "apps/web/src/features/inbox-view/components/InboxEntityDetailRouteView.tsx"
  - "apps/web/src/features/inbox-view/components/InboxList.tsx"
  - "apps/web/src/features/inbox-view/inbox-calendar-preview.ts"
  - "apps/web/src/features/inbox-view/inbox-preview-navigation.ts"
  - "apps/web/src/features/inbox-view/inbox-route-schema.ts"
  - "apps/web/src/features/inbox-view/inbox-route.ts"
  - "apps/web/src/features/inbox-view/inbox-view-context.test.tsx"
  - "apps/web/src/features/inbox-view/inbox-view-context.tsx"
  - "apps/web/src/features/inbox-view/inbox-view.tsx"
  - "apps/web/src/features/inbox-view/route.tsx"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/lib/split-router/router.ts"
  - "apps/web/src/lib/split-router/tests/router.test.ts"
  - "docs/AGENT_GUIDE/channels.md"
  - "docs/AGENT_GUIDE/navigation.md"
severity: user-facing
source: backfilled
---

# fix(web): route inbox previews by block target

[#6898](https://github.com/macro-inc/macro/pull/6898), merged 2026-09-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the params used for the inbox/home view for the open item to use the proper params and search params for that view

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/PreviewPanel.test.tsx`
- `apps/web/src/components/app/split-layout/tests/layoutManager.test.ts`
- `apps/web/src/features/calendar-view/calendar-navigation.test.ts`
- `apps/web/src/features/calendar-view/route.test.ts`
- `apps/web/src/features/channels-view/channels-view-context.test.tsx`
- `apps/web/src/features/channels-view/channels-view.test.tsx`
- `apps/web/src/features/inbox-view/inbox-view-context.test.tsx`
- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/lib/split-router/tests/router.test.ts`

## Prior art

_not recorded_
