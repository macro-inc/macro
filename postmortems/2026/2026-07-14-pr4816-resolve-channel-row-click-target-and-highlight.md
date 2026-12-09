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
source: enriched
---

# fix(inbox): resolve channel row click target and highlight correctly

[#4816](https://github.com/macro-inc/macro/pull/4816), merged 2026-07-14.

## Symptom

Clicking a read channel row could jump to an old notification. Clicking a thread root could open the channel without scrolling or highlighting the root.

## Root cause

`getChannelEntityTarget` treated read whole-channel rows and read thread rows alike, while the adapter decoded identical message and thread IDs as a reply to itself.

## Fix

Resolve whole-channel rows with no unread notification to a latest-message action and keep targeted rows tied to their driving notification. Extract `convertTargetMessage` into `block-channel/utils/target-message.ts` and collapse self-root targets to top-level messages.

## How it was found

_not recorded_

## Prevention

`block-channel/utils/target-message.test.ts` covers target decoding. `next-soup/utils.test.ts` covers channel row click intent.

## Prior art

- [#4761](https://github.com/macro-inc/macro/pull/4761): Addressed another case where channel navigation used the notification instead of the intended message.
