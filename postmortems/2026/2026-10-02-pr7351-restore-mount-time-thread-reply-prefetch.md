---
pr: 7351
title: "fix(channel): restore mount-time thread reply prefetch"
date: 2026-10-02
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Thread/ChannelThread.tsx"
  - "apps/web/src/features/channel/Thread/create-thread-replies-fetch-gate.ts"
  - "apps/web/src/features/channel/Thread/tests/create-thread-replies-fetch-gate.test.ts"
severity: user-facing
source: backfilled
---

# fix(channel): restore mount-time thread reply prefetch

[#7351](https://github.com/macro-inc/macro/pull/7351), merged 2026-10-02.

## Symptom

_not recorded_

## Root cause

[#7189](https://github.com/macro-inc/macro/pull/7189) removed `replyCount() > DEFAULT_VISIBLE_REPLY_GROUP_COUNT` from `createThreadRepliesFetchGate`, so the full `/threads/` fetch only started on expand (still behind that same debounce). Expand paid ~300ms + network instead of reading data already fetched on mount.

## Fix

Restores the pre-[#7189](https://github.com/macro-inc/macro/pull/7189) thread-replies fetch gate: collapsed threads with more than three replies prefetch after the 300ms debounce while mounted, so expanding "N more replies" is a cache hit again.

## How it was found

_not recorded_

## Prevention

- [x] `create-thread-replies-fetch-gate` unit tests (mount debounce, expand debounce, Cmd+F immediate, unmount cancel) — 4 passed
- [x] `just check` — OK
- [x] Browser: after a long thread sits mounted, expand fires no `/threads/` request and renders remaining replies immediately
- [ ] Manual: scroll a busy channel — transient rows should not spam thread fetches; expand a long thread after it stays visible — feels instant


<sub>To show artifacts inline, <a href="https://cursor.com/dashboard/cloud-agents#team-pull-requests">enable</a> in settings.</sub>


<div><a href="https://cursor.com/agents/bc-46f2019c-b627-4176-8df6-fbb059609f6c?cursor_ref=pr_footer&cursor_cta=open_in_web"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-web-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-web-light.png"></picture></a>&nbsp;<a href="https://cursor.com/background-agent?bcId=bc-46f2019c-b627-4176-8df6-fbb059609f6c&cursor_ref=pr_footer&cursor_cta=open_in_cursor"><picture><source media="(prefers-color-scheme: dark)" srcset="https://cursor.com/assets/images/open-in-cursor-dark.png"><source media="(prefers-color-scheme: light)" srcset="https://cursor.com/assets/images/open-in-cursor-light.png"></picture></a>&nbsp;</div>

## Prior art

_not recorded_
