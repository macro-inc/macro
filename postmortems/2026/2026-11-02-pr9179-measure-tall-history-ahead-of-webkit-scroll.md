---
pr: 9179
title: "fix(agents): measure tall history ahead of WebKit scroll gestures"
date: 2026-11-02
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx"
  - "apps/web/src/features/channel/docs/sticky-scrolling.md"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: enriched
---

# fix(agents): measure tall history ahead of WebKit scroll gestures

[#9179](https://github.com/macro-inc/macro/pull/9179), merged 2026-11-02.

## Symptom

An upward fling in a long iPhone agent transcript could stop at a false top even though older messages were loaded.

## Root cause

WebKit compensation stored mid-gesture size corrections visually. Tall history rows grew beyond their estimates without expanding the native scroll range in time.

## Fix

`ThreadList.tsx` keeps rows up to twelve viewports above the reading position measured on WebKit. It adds only a bounded batch of unmeasured rows at a time.

## How it was found

Session telemetry showed the iOS client had loaded and rendered all 63 messages and 33 turns.

## Prevention

`apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx` updates range and history measurement coverage.

## Prior art

- [#6338](https://github.com/macro-inc/macro/pull/6338): Introduced shared WebKit scroll compensation.
