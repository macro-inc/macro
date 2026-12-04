---
pr: 12507
title: "fix(calls): open sidebar live calls in the waiting room"
date: 2026-11-30
area: "calls"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.test.tsx"
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/channel/Call/ChannelCallTab.tsx"
  - "apps/web/src/features/channel/Call/open-channel-call-tab.ts"
  - "apps/web/src/features/channel/Call/tests/channel-call-auto-join.test.tsx"
  - "apps/web/src/features/channel/Call/tests/open-channel-call-tab.test.ts"
  - "apps/web/src/features/channel/Channel/ChannelDetail.tsx"
  - "apps/web/src/features/channel/Channel/link.ts"
  - "apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx"
  - "apps/web/src/features/channel/Channel/use-channel-tab-items.tsx"
  - "apps/web/src/features/channels-view/AGENTS.md"
  - "apps/web/src/features/channels-view/live-calls-sidebar.tsx"
  - "apps/web/src/features/meetings/components/live-calls-sidebar.test.tsx"
  - "apps/web/src/lib/i18n/locales/en/calls.ts"
  - "docs/agent-guide/calls.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(calls): open sidebar live calls in the waiting room

[#12507](https://github.com/macro-inc/macro/pull/12507), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

Selecting a live channel or DM call in Chat's Live section immediately
started joining, before the call's pre-join screen was shown.

## Fix

- Open the selected call's existing waiting room from both Chat sidebar
  layouts, keeping click, touch, Enter, and Space on the same action.
- Preserve the selected session through navigation and explicit Join or
  retry, rather than joining a replacement call.
- Keep already-joined calls on their existing return-to-call path and
  quick calls on their meeting-link setup path.
- Allow session-bound pre-join navigation without expanding native call
  media, while preserving native return-to-call behavior.
- Extend existing navigation and join regressions and update the call
  navigation guides.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-channel/component/NewChannelBlockAdapter.test.tsx`
- `apps/web/src/features/channel/Call/tests/channel-call-auto-join.test.tsx`
- `apps/web/src/features/channel/Call/tests/open-channel-call-tab.test.ts`
- `apps/web/src/features/channel/Channel/tests/channel-detail-navigation.test.tsx`
- `apps/web/src/features/meetings/components/live-calls-sidebar.test.tsx`

## Prior art

_not recorded_
