---
pr: 4629
title: "fix(sidebar): polish unread widget hover preview"
date: 2026-07-08
area: "sidebar"
crates: []
paths:
  - "js/app/packages/app/component/app-sidebar/channels-unread-widget.tsx"
  - "js/app/packages/channel/DebugSuspense.tsx"
  - "js/app/packages/channel/StandaloneThread/ReadonlyThread.tsx"
  - "js/app/packages/channel/StandaloneThread/Replies.tsx"
  - "js/app/packages/channel/StandaloneThread/Root.tsx"
  - "js/app/packages/channel/StandaloneThread/context.ts"
  - "js/app/packages/channel/Thread/reply-list-meta.ts"
  - "js/app/packages/queries/channel/channel-messages.ts"
severity: user-facing
source: enriched
---

# fix(sidebar): polish unread widget hover preview

[#4629](https://github.com/macro-inc/macro/pull/4629), merged 2026-07-08.

## Symptom

Unread sidebar hover cards could close on notification refresh and did not reliably show the unread reply in view.

## Root cause

Widget rows could remount on notification updates, and the thread preview lacked unread anchors and a shared hover lifecycle.

## Fix

`channels-unread-widget.tsx` keys rows by entity ID, coordinates hover cards, and prefetches message and reply data. `ReadonlyThread` and `Replies` accept unread IDs and loading or retry UI so the view can pin the first unread reply.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
