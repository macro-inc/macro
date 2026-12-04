---
pr: 8766
title: "fix(agents): keep a routine opened from a link clear of the phone back button"
date: 2026-10-24
area: "agents"
crates:
  - "web"
paths:
  - "apps/web/src/features/agents-view/views/AgentsView.tsx"
severity: user-facing
source: backfilled
---

# fix(agents): keep a routine opened from a link clear of the phone back button

[#8766](https://github.com/macro-inc/macro/pull/8766), merged 2026-10-24.

## Symptom

_not recorded_

## Root cause

On a phone, a routine opened from a mention is a front pane with the floating back button, and its "Routines" breadcrumb sat partly under that button. The Agents main area, which hosts the routine view on both paths (a mention and Agents > Routines), reserved only the status bar (`--safe-top`), not the floating header strip.

## Fix

- The Agents main area reserves `--mobile-content-inset-top` (status bar plus floating header) on touch, the same spacer `ChangesSplit` and the full-frame rule in `.agents/rules/web/mobile.md` use, and resets that inset to `0px` for its children so nested headers and panels do not reserve it again.
- On touch the main area hosts the Routines pages; conversations open as their own agent pane. Agents > Routines opened from the dock has no floating header, so its spacing is unchanged at a 0px safe area. On a notched phone, the routines list header no longer adds the status bar a second time (with a 47px safe area its title moves from 110px to 63px from the top).
- Desktop is unchanged: every class involved is `touch:` only.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
