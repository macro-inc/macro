---
pr: 10385
title: "fix(agent-navigation): open each item once in one tab, with a safe Undo"
date: 2026-11-12
area: "agent-navigation"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/agent-navigation/primitives/apply-ui-command.test.tsx"
  - "apps/web/src/features/agent-navigation/primitives/apply-ui-command.ts"
  - "apps/web/src/features/agent-navigation/primitives/arrival-motion.ts"
  - "apps/web/src/features/agent-navigation/views/agent-navigation.tsx"
  - "apps/web/src/lib/analytics/app-events.ts"
  - "apps/web/src/lib/core/agent-session/ui-client.test.ts"
  - "apps/web/src/lib/core/agent-session/ui-client.ts"
  - "docs/agent-guide/ai-chat.md"
severity: user-facing
source: backfilled
---

# fix(agent-navigation): open each item once in one tab, with a safe Undo

[#10385](https://github.com/macro-inc/macro/pull/10385), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Agent navigation (`macro.ui.open`, behind `enable-agent-navigation`) shipped with five problems left open in review on #10136, all to fix before the flag goes to anyone:

1. Undo released the read hold before the pane's departure, so a read marker could mount and mark the agent-opened item read in the ~200ms before the pane went.
2. When a leave guard (unsaved edits) refused the removal, Undo ignored it: the departure had already played with its end state held, so the pane stayed open but invisible.
3. A view already on screen whose route has no claim (Tasks, Home, other list views) wasn't recognised, so the agent opened a second pane on it.
4. A full layout answered `no_room` before checking what was shown, so the person got an Open notice for an item already on screen.
5. The tab id lives in sessionStorage, which a browser copies into a tab duplicated or opened from this one: both live tabs answered to one id and both opened the pane.

## Fix

Undo:

```
Undo ─▶ departure (read hold kept) ─▶ restoreLayout / remove ─▶ pane gone? ── yes ─▶ others settle
                                                                          └─ no (guard kept it,
                                                                             newer navigation won)
                                                                             ─▶ departure plays back,
                                                                                Undo offered again
```

The router call still runs after the departure, so an open landing during it counts as a layout change and Undo takes away only its own pane.

Tab id: it stays in sessionStorage, so every reload keeps it, including one without `pagehide` (a crash, a discarded tab, the iOS app's web content process restarting). Live pages compare ids on a BroadcastChannel:

```
page takes id X ─▶ hello {X, when taken} ─▶ another live page holds X?
                                               ├─ it took X earlier ─▶ it answers; this page mints its own
                                               └─ it took X later   ─▶ it mints its own
pagehide ─▶ leave the channel      pageshow (from bfcache) ─▶ rejoin, hello again
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/agent-navigation/primitives/apply-ui-command.test.tsx`
- `apps/web/src/lib/core/agent-session/ui-client.test.ts`

## Prior art

_not recorded_
