---
pr: 13706
title: "fix(desktop): drop the Alt+Enter shortcut the Unified List no longer has"
date: 2026-12-04
area: "desktop"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/settings/Shortcuts.tsx"
severity: user-facing
source: written
---

# fix(desktop): drop the Alt+Enter shortcut the Unified List no longer has

[#13706](https://github.com/macro-inc/macro/pull/13706), merged YYYY-MM-DD.

## Symptom

Settings › Keyboard shortcuts listed Alt+Enter, "Open item in place of the
preview", under Unified List. Pressing it on a highlighted row did nothing,
with or without the reading pane.

## Root cause

The `opt+enter` handler ("Open in place of the whole Preview Pair") was
removed with the Preview Pair split model in #6697. `Shortcuts.tsx` is a
hand-written list, so its entry stayed, and the list hotkeys
(`use-soup-view-hotkeys.ts`) register only Enter and Shift+Enter.

## Fix

Remove the entry from the Unified List section. The feature it named no
longer exists, so listing nothing is correct; bringing the action back would
be a product change.

## How it was found

An automated exploration of the Linux desktop app pressed every listed Unified
List shortcut and saw Alt+Enter change nothing.

## Prevention

None added in code. The shortcuts page is static data with no link to the
hotkey registry, and a unit test that an entry is absent would only restate
that constant. Generating the page from the registry (as the `?` sheet does)
would remove this class of bug and is a larger change.

## Prior art

- #2664: the reverse case, a listed Cmd+Esc lacked its registration; fixed by
  editing the handler and `Shortcuts.tsx` together.
- #10993, #11277, #11752: shortcut behavior changes that updated
  `Shortcuts.tsx` in the same PR, the habit #6697 missed.
- #919: stale hotkey hints in the command palette, fixed with
  `hasValidHotkey` against the registry; the settings page has no such check.
