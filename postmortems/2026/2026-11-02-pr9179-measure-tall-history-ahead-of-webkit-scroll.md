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
source: backfilled
---

# fix(agents): measure tall history ahead of WebKit scroll gestures

[#9179](https://github.com/macro-inc/macro/pull/9179), merged 2026-11-02.

## Symptom

_not recorded_

## Root cause

On iPhone, scrolling up a long agent transcript stops dead at what looks like the top of the history, with older messages still above it.

The session log is not cut off. The server serves the whole log, and the client's load and render telemetry for the reported session shows all 63 messages and 33 turns folded and rendered on the iOS app. The stop comes from `ThreadList`'s WebKit scroll compensation. WebKit ends momentum on any `scrollTop` write, so mid-gesture size corrections go into a visual adjustment instead of the native scroll range. Transcript rows are far taller than the list's 96px estimate (single replies here run to 100+ KB of tool output). Rows measured during a fling therefore grow only the adjustment, and the fling runs into native `scrollTop` 0 while real content remains above. Channels avoid this by loading older pages ahead of the user. A transcript already holds every message; they are just unmeasured.

The triage suggested paging older log rows from the server on scroll. I did not do that: the rows are already loaded, so paging would not move the false top.

## Fix

- On WebKit (where scroll compensation is active), `ThreadList`'s range extractor keeps rows up to twelve viewports above the reading position mounted and measured before a gesture reaches them. Each range pass adds at most six unmeasured rows, so mount cost stays bounded. When a pass stops at that cap, the next measurement starts another pass; TanStack would otherwise reuse the same indexes until the user scrolled. The six-viewport pagination trigger is unchanged.
- Other browsers are unaffected. Channels on iOS benefit too.
- Docs: the sticky-scrolling notes and the agent-guide transcript section describe the buffer.

Verification:
- New unit test in `thread-list-pagination.test.tsx`: red without the change, green with it. All 189 channel list tests pass.
- Browser repro with a scratch harness, not committed: 63 rows shaped like the reported session, Chromium with an iPhone UA so the WebKit compensation path is active, CDP wheel flings. I counted how often native `scrollTop` hit 0 while an adjustment was pending:

  | fling length | before | 6 viewports | 12 viewports (shipped) |
  | --- | --- | --- | --- |
  | 1,600px | 0 | 0 | 0 |
  | 9,000px | 4 | 0 | 0 |
  | 14,000px | 3 | 3 | 0 |

  Real iOS momentum physics cannot be reproduced headlessly. A physical-device check is still worthwhile.

MACRO-01a1884f-10c4-782e-8c4f-8283fbec08c7
Task: https://macro.com/app/task/01a1884f-10c4-782e-8c4f-8283fbec08c7

Macro tasks:
- MACRO-4329

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Channel/tests/thread-list-pagination.test.tsx`

## Prior art

_not recorded_
