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
source: enriched
---

# fix(calls): open sidebar live calls in the waiting room

[#12507](https://github.com/macro-inc/macro/pull/12507), merged 2026-11-30.

## Symptom

Selecting a live call in the Chat sidebar could immediately start joining before showing the waiting room.

## Root cause

Sidebar navigation opened the call tab without distinguishing an existing session's waiting room from return or join behavior.

## Fix

`open-channel-call-tab.ts`, `ChannelDetail.tsx`, and `ChannelCallTab.tsx` carry a prejoin call ID through navigation. Explicit Join or retry stays bound to the selected session.

## How it was found

_not recorded_

## Prevention

`live-calls-sidebar.test.tsx`, `channel-call-auto-join.test.tsx`, and the call navigation tests cover prejoin and return behavior.

## Prior art

- [#10373](https://github.com/macro-inc/macro/pull/10373): Prevented rejoin from opening a different call session.
- [#11345](https://github.com/macro-inc/macro/pull/11345): Fixed return navigation for active calls.
