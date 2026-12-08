---
pr: 14658
title: "fix(create-menu): keep search keys while the layout loads"
date: 2026-12-08
area: "create-menu"
crates:
  - "apps/web"
paths:
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/command/create-menu-commands.ts"
  - "apps/web/src/features/command/Launcher.chord.test.tsx"
  - "apps/web/src/features/command/core/pending-create-menu-search.ts"
  - "apps/web/src/features/command/core/pending-create-menu-search.test.ts"
severity: user-facing
source: written
---

# fix(create-menu): keep search keys while the layout loads

[#14658](https://github.com/macro-inc/macro/pull/14658), merged 2026-12-08.

## Symptom

The first letters typed immediately after opening the create menu with C could
disappear in Search mode on the first open after a page load.

## Root cause

The search input mounts inside a lazy layout. The pending-layout hotkey guard
prevented shortcuts from creating items or reaching the underlying view, but
cancelled those keys without retaining their text.

## Fix

Keep printable keydown text and Backspace edits during that loading window.
The layout consumes the text when it mounts. Closing the menu, disabling Search
mode, or unmounting the command registrations clears it. The existing lazy
imports stay lazy; no chunks are added to startup downloads. Composition and
modifier shortcuts retain their existing handling.

## How it was found

A cold-open browser walk sent C followed immediately by a letter. The input
took focus only after the lazy layout loaded, and its value was empty.

## Prevention

Pure buffer tests cover case, Backspace, command exclusion, one-time consumption,
and clearing between openings. The existing delayed-layout chord regression
still covers shortcut suppression and continued typing after mount; its text
expectation fails against the preceding implementation. Search-mode-off
shortcuts remain covered.

## Prior art

- #13832 gated cold-open shortcuts but intentionally did not retain typed text.
- #14066 retained keys across asynchronous text-editor initialization.
- #13918 scoped buffered input to the active initialization window.
- #7807 warms lazy routes on idle; preloading alone leaves an early-open race.
- #11104 keeps shared lazy loads alive across component unmounts.
