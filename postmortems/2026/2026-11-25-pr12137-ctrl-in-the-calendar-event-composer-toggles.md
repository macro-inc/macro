---
pr: 12137
title: "fix(desktop): Ctrl+; in the calendar event composer toggles Settings"
date: 2026-11-25
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.test.tsx"
  - "apps/web/src/features/block-calendar/components/EventComposerSplit.tsx"
severity: user-facing
source: enriched
---

# fix(desktop): Ctrl+; in the calendar event composer toggles Settings

[#12137](https://github.com/macro-inc/macro/pull/12137), merged 2026-11-25.

## Symptom

Ctrl+Semicolon in the event composer opened the Linux emoji picker instead of Settings.

## Root cause

In `EventComposerSplit.tsx`, an isolated composer hotkey scope stopped the lookup before the global shortcuts.

## Fix

Remove the isolated scope and let focus use the popover split's scope. The global settings binding can then claim the key.

## How it was found

A native Linux reproduction showed the keydown went unhandled, and the new component test failed before the fix.

## Prevention

Add a global hotkey test in `features/block-calendar/components/EventComposerSplit.test.tsx`.

## Prior art

None found.
