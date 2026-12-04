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
source: backfilled
---

# fix(sidebar): polish unread widget hover preview

[#4629](https://github.com/macro-inc/macro/pull/4629), merged 2026-07-08.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Polishes the sidebar Unread widget hover preview: a shared hover manager guarantees a single card with hover-intent open, fast warm switching, and prompt dismissal; thread data is prefetched on hover with skeleton and per-thread error/retry states while loading; and the preview now anchors on the unread message itself — replies are windowed to the first unread, marked with the New flag and accent rail, and pinned into view. Rows are keyed by entity id so notification refreshes no longer remount them and close an open card.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
