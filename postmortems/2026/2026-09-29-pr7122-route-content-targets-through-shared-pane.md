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
source: enriched
---

# fix(search): route content targets through shared pane navigation

[#7122](https://github.com/macro-inc/macro/pull/7122), merged 2026-09-29.

## Symptom

Search clicks and channel-message mentions could open the right entity but lose the
target location when a workspace redirected or reused a pane.

## Root cause

Target delivery relied on individual open paths and did not consistently survive a route
redirect, destination reuse, or repeat activation.

## Fix

`apps/web/src/components/app/split-layout/split-router/content-navigation.ts` routes
target requests through the shared split router. Routed and legacy readers consume fresh
targets for channel messages, email messages, markdown nodes, PDF passages, agent turns,
and call transcript segments. Channel notification reads wait for navigation to apply.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/next-soup/search-navigation.test.ts` and
`search-navigation-readers.test.tsx` cover target types and readers.
`apps/web/src/components/app/split-layout/tests/layoutManager.test.ts` and
`apps/web/src/lib/split-router/tests/router.test.ts` cover routed delivery and pane
reuse, with additional adapter tests.

## Prior art

None found.
