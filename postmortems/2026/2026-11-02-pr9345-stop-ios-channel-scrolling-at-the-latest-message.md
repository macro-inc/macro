---
pr: 9345
title: "fix(channels): stop iOS channel scrolling at the latest message"
date: 2026-11-02
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx"
  - "apps/web/src/features/channel/docs/sticky-scrolling.md"
  - "docs/agent-guide/channels.md"
severity: user-facing
source: enriched
---

# fix(channels): stop iOS channel scrolling at the latest message

[#9345](https://github.com/macro-inc/macro/pull/9345), merged 2026-11-02.

## Symptom

An iOS channel could scroll beyond its latest message into a large blank area during a fling.

## Root cause

WebKit momentum compensation shifted rows but left the virtual sizer at its full logical height, so the native scroll range extended beyond the last shifted row.

## Fix

Adjust the sizer in `apps/web/src/features/channel/Channel/ThreadList.tsx` with the active gesture compensation. The scroll range ends with the shifted rows.

## How it was found

The simulator reproduced thousands of pixels of blank space with tall messages in a cold channel.

## Prevention

Update `apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx`.

## Prior art

- [#9232](https://github.com/macro-inc/macro/pull/9232): removed the bottom-edge release that previously obscured this gap.
