---
pr: 11491
title: "fix(external-chat): keep the message being read in place as history loads above"
date: 2026-11-19
area: "external-chat"
crates:
  - "web"
paths:
  - "apps/web/src/features/external-chat/AGENTS.md"
  - "apps/web/src/features/external-chat/views/external-chat-view.tsx"
  - "apps/web/src/lib/core/util/scrollAnchor.test.ts"
  - "apps/web/src/lib/core/util/scrollAnchor.ts"
  - "apps/web/tests/functional/whatsapp-linked.spec.ts"
severity: user-facing
source: backfilled
---

# fix(external-chat): keep the message being read in place as history loads above

[#11491](https://github.com/macro-inc/macro/pull/11491), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

In a WhatsApp chat on the web, a reader scrolled up saw the message they were reading move down by the height of any older rows that arrived above it: imported phone history landing in batches, or an earlier page. Task: https://macro.com/app/task/01a1f4f3-5961-74a3-9ddc-3172c6818ff9

The view corrected for rows added above from an effect that ran before `<For>` had inserted them. Logged in the functional fixture, the effect saw 32 rows in the DOM against 42 in the data, and a scrollHeight of 1528 that was 1974 a microtask later, so `scrollHeight - clientHeight - fromBottom` changed nothing.

## Fix

The view now does what scroll anchoring would. While the reader is scrolled up, it takes the first message (or system line) in view as they scroll. The ResizeObserver that already pins the bottom restores that row after layout and before paint, whenever the content or viewport changes size. The scroller keeps `overflow-anchor: none`, so following the bottom works the same everywhere, and WebKit has no scroll anchoring anyway, so every engine gets the same JS anchoring. This uses the shared `@core/util/scrollAnchor` primitives that the split layout and documents use.

```
reader scrolls ─► capture first row in view (only once content is the height the observer last saw)
rows land/grow ─► layout ─► ResizeObserver ─► following? pin bottom : restore captured row
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/lib/core/util/scrollAnchor.test.ts`
- `apps/web/tests/functional/whatsapp-linked.spec.ts`

## Prior art

_not recorded_
