---
pr: 10587
title: "fix(agents): edit a queued message in place without repeating its text"
date: 2026-11-13
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-agent/browser-test/README.md"
  - "apps/web/src/features/block-agent/browser-test/queued.browser.e2e.ts"
  - "apps/web/src/features/block-agent/browser-test/queued.html"
  - "apps/web/src/features/block-agent/browser-test/queued.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx"
  - "apps/web/src/features/block-agent/ui/QueuedPrompts.tsx"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agents): edit a queued message in place without repeating its text

[#10587](https://github.com/macro-inc/macro/pull/10587), merged 2026-11-13.

## Symptom

_not recorded_

## Root cause

Opening a queued message in an agent session (Up from the composer, or a click on the row) showed its text twice: the one-line preview stayed in the row's header while a second editor opened below it. Edits also autosaved on a debounce, which sent a server edit for an untouched row whose markdown re-serialized differently, and there was no way to abandon typing.

## Fix

```
closed:   [ preview (one line, truncated)      Queued  Steer  x ]
open:     [ editor (same slot, scrolls)         Queued  Steer  x ]
           Enter  -> save, close, focus composer (Shift+Enter: newline)
           Escape -> restore saved text, close, focus composer
           focus leaves the row (composer, another row, a tap away) -> save, close
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-agent/browser-test/README.md`
- `apps/web/src/features/block-agent/browser-test/queued.browser.e2e.ts`
- `apps/web/src/features/block-agent/browser-test/queued.html`
- `apps/web/src/features/block-agent/browser-test/queued.tsx`
- `apps/web/src/features/block-agent/ui/QueuedPrompts.test.tsx`

## Prior art

_not recorded_
