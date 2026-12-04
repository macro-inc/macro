---
pr: 9767
title: "fix(agents): allow expanding collapsed tool calls while generating"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/block-agent/CHANNEL_BLOCK_NOTES.md"
  - "apps/web/src/features/block-agent/browser-test/session.ts"
  - "apps/web/src/features/block-agent/browser-test/transcript.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/transcript.html"
  - "apps/web/src/features/block-agent/browser-test/transcript.tsx"
  - "apps/web/src/features/block-agent/component/Transcript.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channel/Channel/tests/thread-list-hold.test.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): allow expanding collapsed tool calls while generating

[#9767](https://github.com/macro-inc/macro/pull/9767), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

While an agent reply streams, the transcript stays pinned to its end, so everything above the growing text keeps moving up. Clicking **Called N tools** mid-stream either missed or opened the group only for it to scroll straight away. The new browser regression reproduces both on `main`:

- **Desktop:** a 250 ms click on the group header is lost (`aria-expanded` stays `false`) because the header leaves the pointer before mouseup.
- **Phone:** the tap opens the group, but within a second the transcript carries it 376 px up and away.

MACRO-4363

## Fix

The patched TanStack virtualizer re-pins the end whenever a row grows while the offset is within `scrollEndThreshold` of it. While the reader holds a position, that threshold becomes `-Infinity`, so nothing counts as "at the end".

```
press [aria-expanded] in a row ──▶ holding = true
   row growth: no re-pin · appended rows: no follow · viewport/inset changes: offset kept
user scrolls down to the end, or scrollToLatest / scrollToMessage / scrollToElement ──▶ holding = false
```

Key anchoring for prepends is unchanged, because `anchorTo` stays `end`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/browser-test/session.ts`
- `apps/web/src/features/block-agent/browser-test/transcript.browser.e2e.ts`
- `apps/web/src/features/block-agent/browser-test/transcript.html`
- `apps/web/src/features/block-agent/browser-test/transcript.tsx`
- `apps/web/src/features/channel/Channel/tests/thread-list-hold.test.tsx`

## Prior art

_not recorded_
