---
pr: 9257
title: "fix(sync): stop reopened markdown docs from silently dropping edits"
date: 2026-11-02
area: "sync"
crates:
  - "collaboration"
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
  - "docs/architecture/sync-router.md"
  - "packages/collaboration/src/sync-service/router.ts"
severity: user-facing
source: backfilled
---

# fix(sync): stop reopened markdown docs from silently dropping edits

[#9257](https://github.com/macro-inc/macro/pull/9257), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

People editing the same markdown document at once could silently drift apart. If one of them navigated away from a Drive or Task markdown document and back in the same page, their edits stopped reaching anyone else, while everyone else's edits kept arriving. Their edits were kept locally and only went out after a page reload, sometimes minutes later, and peers that then received the backlog failed to import it and reset.

Two problems combine:

- The Drive/Task markdown view never closed the sync source it opened, so every open (and every access reload) leaked a live sync connection.
- On the `sync-via-gateway` transport, `SyncRouterTransport.attach()` gave a reopened document that leaked socket. The Durable Object sends `RemoteInitialSync` once per downstream connection, so the new source never received one, timed out after 10 s, and `pushUpdate` refused every edit from then on.

Since the gateway rollout, "Failed to receive initial sync" in browser logs rose from 1–28 a day to 84–319 a day, and most of those follow a second open of the same document in the same page. Write-ahead-log backlogs of 200 to 2,000 undelivered edits appeared; one was delivered only after a 26-minute outage.

## Fix

```
before                                  after
attach(doc) ─► route                    attach(doc) ─► owner socket ─┐
attach(doc) ─► same route,              attach(doc) ─► owner socket ─┴─► route
               no initial sync,           joining an open route re-subscribes it:
               edits never sent           a fresh initial sync for the new owner;
                                          current owners see a close, then a reconnect
                                        last owner closes ─► RouterUnsubscribe
```

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
