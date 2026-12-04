---
pr: 7122
title: "fix(search): route content targets through shared pane navigation"
date: 2026-09-29
area: "search"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/SplitLayout.tsx"
  - "apps/web/src/components/app/split-layout/layoutManager.ts"
  - "apps/web/src/components/app/split-layout/mobile/createMobileSwipeLayout.ts"
  - "apps/web/src/components/app/split-layout/split-router/app-route-shell.tsx"
  - "apps/web/src/components/app/split-layout/split-router/content-navigation.ts"
  - "apps/web/src/components/app/split-layout/split-router/legacy-route.ts"
  - "apps/web/src/components/app/split-layout/splitRouterLayout.ts"
  - "apps/web/src/components/app/split-layout/tests/activity-registration.test.tsx"
  - "apps/web/src/components/app/split-layout/tests/layoutManager.test.ts"
  - "apps/web/src/components/entity-detail/EntityDetail.tsx"
  - "apps/web/src/features/agents-view/components/AgentSessionPane.tsx"
  - "apps/web/src/features/agents-view/route.test.tsx"
  - "apps/web/src/features/agents-view/route.tsx"
  - "apps/web/src/features/block-agent/agent-route.ts"
  - "apps/web/src/features/block-agent/component/Block.tsx"
  - "apps/web/src/features/block-agent/component/session-read-hosts.test.tsx"
  - "apps/web/src/features/block-agent/primitives/create-agent-route-target.ts"
  - "apps/web/src/features/block-call/component/CallBlockAdapter.test.tsx"
  - "apps/web/src/features/block-call/component/CallBlockAdapter.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.test.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/block-email/EmailBlockAdapter.test.tsx"
  - "apps/web/src/features/block-email/EmailBlockAdapter.tsx"
  - "apps/web/src/features/block-md/component/Block.tsx"
  - "apps/web/src/features/block-md/markdown-route.ts"
  - "apps/web/src/features/block-md/primitives/create-markdown-route-navigation.ts"
  - "apps/web/src/features/block-pdf/component/Block.tsx"
  - "apps/web/src/features/block-pdf/component/PdfDocument.test.tsx"
  - "apps/web/src/features/block-pdf/component/PdfDocument.tsx"
  - "apps/web/src/features/block-pdf/pdf-route.ts"
  - "apps/web/src/features/block-pdf/primitives/create-pdf-route-target.ts"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channels-view/channels-route.ts"
  - "apps/web/src/features/channels-view/components/ChannelDetailView.test.tsx"
  - "apps/web/src/features/channels-view/components/ChannelDetailView.tsx"
  - "apps/web/src/features/drive-view/route.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
  - "apps/web/src/features/drive-view/views/PdfDetail.tsx"
  - "apps/web/src/features/email-thread/context/email-thread-context.ts"
  - "apps/web/src/features/email-thread/primitives/email-thread-state.ts"
  - "apps/web/src/features/email-thread/primitives/thread-navigation-target.test.ts"
  - "apps/web/src/features/email-view/components/EmailDetailView.tsx"
  - "apps/web/src/features/email-view/email-route.ts"
  - "apps/web/src/features/home/components/HomeEntityDetailRouteView.tsx"
  - "apps/web/src/features/home/home-preview-navigation.ts"
  - "apps/web/src/features/home/route.tsx"
  - "apps/web/src/features/next-soup/search-navigation-readers.test.tsx"
  - "apps/web/src/features/next-soup/search-navigation.test.ts"
  - "apps/web/src/features/next-soup/search-navigation.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/lib/split-router/layout.ts"
  - "apps/web/src/lib/split-router/router.ts"
  - "apps/web/src/lib/split-router/tests/router.test.ts"
  - "apps/web/src/lib/split-router/types.ts"
  - "docs/AGENT_GUIDE/navigation.md"
  - "docs/AGENT_GUIDE/surfaces.md"
severity: user-facing
source: backfilled
---

# fix(search): route content targets through shared pane navigation

[#7122](https://github.com/macro-inc/macro/pull/7122), merged 2026-09-29.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Search results and channel-message mentions could lose their location when navigation redirected into a workspace or reused an already-open item. Route search now carries targets for channel messages, email messages, Markdown nodes, PDF passages, agent turns, and call transcript segments.

- Use the shared router to deliver compatible target namespaces to the owning pane, preserving its workspace and filters; issue a fresh request for repeated clicks and clear stale target fields.
- Read targets in both routed details and legacy adapters, including channel @mentions, AI-generated channel mentions, new-tab URLs, and mobile fallbacks. Keep saved message/thread pairs together and clear route-owned targets without cancelling newer mention or preview requests.
- Mark channel notifications read after routed navigation applies or a native pane is promoted, so cancelled or unavailable opens leave them unread.
- Add regression coverage for all six target types, pane reuse, repeated activation, Home cleanup, and native navigation; update the app navigation guide.

Validation: CI passes 9,452 tests; 645 focused navigation, route, adapter, and link-parser tests and 64 PDF/search tests pass locally, along with full frontend TypeScript checking and `just check`. The rebased preview verifies channel search and channel mention targets with cold and repeated opens. Earlier browser verification also covers Markdown and email targets, pane reuse, and opening a channel hit in a new tab.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/split-layout/tests/activity-registration.test.tsx`
- `apps/web/src/components/app/split-layout/tests/layoutManager.test.ts`
- `apps/web/src/features/agents-view/route.test.tsx`
- `apps/web/src/features/block-agent/component/session-read-hosts.test.tsx`
- `apps/web/src/features/block-call/component/CallBlockAdapter.test.tsx`
- `apps/web/src/features/block-channel/component/NewChannelBlockAdapter.test.tsx`
- `apps/web/src/features/block-email/EmailBlockAdapter.test.tsx`
- `apps/web/src/features/block-pdf/component/PdfDocument.test.tsx`
- `apps/web/src/features/channels-view/components/ChannelDetailView.test.tsx`
- `apps/web/src/features/email-thread/primitives/thread-navigation-target.test.ts`
- `apps/web/src/features/next-soup/search-navigation-readers.test.tsx`
- `apps/web/src/features/next-soup/search-navigation.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`
- `apps/web/src/lib/split-router/tests/router.test.ts`

## Prior art

_not recorded_
