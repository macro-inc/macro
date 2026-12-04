---
pr: 9348
title: "fix(channels): open rail splits without waiting for notifications"
date: 2026-11-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Channel/channel-actions.ts"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx"
  - "apps/web/src/features/channels-view/components/rail/ChannelsRail.tsx"
  - "apps/web/src/features/next-soup/actions/entity-action-context.ts"
  - "apps/web/src/features/next-soup/utils.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.test.ts"
  - "apps/web/src/features/soup/createSoupEntityActions.ts"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: backfilled
---

# fix(channels): open rail splits without waiting for notifications

[#9348](https://github.com/macro-inc/macro/pull/9348), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

Opening a conversation in a new split from the Chat rail, by shift-click or with `Open in new split`, waited on a network request before anything happened. Nothing changes on screen during that wait, so a slow response looks like an ignored click. We measured 1.3 to 4.3 seconds on one conversation. A plain click never sends this request, so only split opens felt broken.

Both paths fetched the conversation's full notification edge first. A rail split opens at latest or at the row's explicit target, so that response only ever drove read marking.

## Fix

Both paths now use the deferred open that mobile already uses (#7706), which hydrates after the open is accepted.

```text
before   press -> fetch notifications -> open split -> mark seen
after    press -> open split -> fetch notifications -> mark seen
```

On a preview build the split now appears 0.3 to 0.4 seconds after the press with that request held open, on both paths, and on the sectioned rail from #9274 as well as the original one.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channels-view/components/rail/ChannelsRail.test.tsx`
- `apps/web/src/features/soup/createSoupEntityActions.test.ts`

## Prior art

_not recorded_
