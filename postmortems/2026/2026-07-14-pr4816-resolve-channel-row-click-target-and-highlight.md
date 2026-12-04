---
pr: 4816
title: "fix(inbox): resolve channel row click target and highlight correctly"
date: 2026-07-14
area: "inbox"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-channel/component/NewChannelBlockAdapter.tsx"
  - "apps/web/src/features/block-channel/utils/link.ts"
  - "apps/web/src/features/block-channel/utils/target-message.test.ts"
  - "apps/web/src/features/block-channel/utils/target-message.ts"
  - "apps/web/src/features/channel/Channel/Channel.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/entity/types/entity.ts"
  - "apps/web/src/features/next-soup/soup-view/create-soup-entity-actions.ts"
  - "apps/web/src/features/next-soup/utils.test.ts"
  - "apps/web/src/features/next-soup/utils.ts"
severity: user-facing
source: backfilled
---

# fix(inbox): resolve channel row click target and highlight correctly

[#4816](https://github.com/macro-inc/macro/pull/4816), merged 2026-07-14.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Channel inbox rows resolved their click target inconsistently: a read whole-channel row jumped to a stale notification far above the latest instead of opening at the bottom, and read thread rows fell back to `{root, root}` — which the channel decoder reads as a reply-within-itself, matching nothing and highlighting nothing. Now a whole-channel row with no unread notification opens at latest, thread/message rows target their driving notification regardless of read state, and `convertTargetMessage` (extracted into a pure, unit-tested module) collapses a message that is its own thread root to a top-level target so it highlights.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-channel/utils/target-message.test.ts`
- `apps/web/src/features/next-soup/utils.test.ts`

## Prior art

_not recorded_
