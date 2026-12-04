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
source: backfilled
---

# fix(desktop): Ctrl+; in the calendar event composer toggles Settings

[#12137](https://github.com/macro-inc/macro/pull/12137), merged 2026-11-25.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-37: Ctrl+; in the calendar event composer opens the GTK emoji picker instead of Settings, and swallows the next Escapes

## Fix

The event composer created a detached hotkey scope (it registered no commands), so the scope walk stopped before `global` and Ctrl+; (toggle settings) never ran or claimed the key, letting WebKitGTK open its emoji picker. This drops that scope, so focus in the composer activates the popover split's scope, which reaches `global` as in the routine, project and folder composers (where single-key global shortcuts such as `c` and `g` also run from buttons).

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-37/evidence/after/steps.json`: the Ctrl+; keydown is prevented with both key-ups, Settings toggles on and back off, and the first Escape closes the composer.
- **Checks:** `just check`, `bun run check` in apps/web (type-check, biome), vitest over block-calendar, calendar, core/hotkey and split-layout (948 passed; 1 failure in `use-event-editor.test.ts` also fails without this change), new test `EventComposerSplit.test.tsx` "runs global hotkeys from its fields"
- **CI:** `CI gate` passed on 7e2b07f after one rerun of `Web App / Browser Tests`, whose first run timed out at 60 s in an unrelated test ("only the lab origin is reachable, even with no allowlist"). `email_e2e_browser.yml` and `email_e2e.yml` pass on the branch.

## Prior art

_not recorded_
