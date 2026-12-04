---
pr: 12447
title: "fix(notifications): keep cleared rows hidden until the inbox is read again"
date: 2026-12-02
area: "notifications"
crates:
  - "web"
paths:
  - "apps/web/src/features/home/work-feed/primitives/work-feed.ts"
  - "apps/web/src/features/home/work-feed/queries/work-feed-query.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-clear.ts"
  - "apps/web/src/features/notifications-inbox/core/inbox-row.ts"
  - "apps/web/src/features/notifications-inbox/queries/inbox-clears.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-clear.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-live-changes.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-source.test.ts"
  - "apps/web/src/features/notifications-inbox/queries/notification-inbox-source.ts"
  - "apps/web/src/features/notifications-inbox/tests/inbox-source.ts"
  - "apps/web/src/lib/queries/attention-feed/live-attention-feed.test.ts"
  - "apps/web/src/lib/queries/attention-feed/live-attention-feed.ts"
  - "apps/web/src/lib/queries/attention-feed/tests/fake-client.ts"
  - "docs/agent-guide/notifications.md"
severity: user-facing
source: backfilled
---

# fix(notifications): keep cleared rows hidden until the inbox is read again

[#12447](https://github.com/macro-inc/macro/pull/12447), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

After **Clear all** in the notifications inbox, the cleared rows disappeared, came back for a fraction of a second (usually as the end-of-clear toast appeared), then disappeared for good. Several paths could put them back:

- The inbox stopped hiding a finished clear's rows before it read the inbox again, so the cached pages, which still held them, showed through until the read landed.
- A coalesced refetch resolved before the read it was waiting for had landed.
- A live change written into the cached pages read them before a refetch landed and wrote them back after it, restoring the cleared rows and page 1's old next cursor, so a stale cached page 2 showed until its own read finished.
- The cache shows a page read before it stores it, so a live change placed in that gap wrote the replaced page back over the read.
- A read from a replica that lags the clear could still list cleared rows.

## Fix

- A finished clear keeps its rows hidden until the inbox has been read after it. Rows that read still lists stay hidden until a later read lands (one cut short by a change of filter doesn't count); if that read still lists them, the server kept them and they show again. After four failed rechecks they show as the last read listed them, so hiding stays bounded.
- A refetch requested while one runs resolves only after a read that started after the request has landed.
- Live changes are written into the cached pages only between page reads, and only after every page read shown so far is stored, including pages that load during the wait. A read waits for a change being written. A change written while a page loads is placed again once the page lands. A change that waited across a change of filter or cache session is dropped.
- If page reads take longer than 10 seconds to store, or one couldn't be stored (a read that came back in part counts), the change isn't placed on it. The feed is read again, and the change is placed once more on what that read brings; if those pages aren't stored either, the read is what shows. Nothing is written over a read the cache doesn't hold, and a feed read that lands clears the pages read before it.
- A read waits at most 10 seconds for a change being written, so a cache that stops answering can't hold reads. If the change is written after that, the feed is read again over it.
- Undo, a failed undo, a lost undo reply and a clear undone on another device restore exactly the rows the clear hid, at the revisions it hid them. The inbox keeps reading a clear an undo waits on until it knows how the clear ended.
- The Home work feed uses the same live feed and gets the same write ordering.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/notifications-inbox/queries/notification-inbox-clear.test.ts`
- `apps/web/src/features/notifications-inbox/queries/notification-inbox-live-changes.test.ts`
- `apps/web/src/features/notifications-inbox/queries/notification-inbox-source.test.ts`
- `apps/web/src/features/notifications-inbox/tests/inbox-source.ts`
- `apps/web/src/lib/queries/attention-feed/live-attention-feed.test.ts`
- `apps/web/src/lib/queries/attention-feed/tests/fake-client.ts`

## Prior art

_not recorded_
