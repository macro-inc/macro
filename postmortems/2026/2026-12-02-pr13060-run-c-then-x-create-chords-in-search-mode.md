---
pr: 13060
title: "fix(desktop): run C-then-X create chords in search mode"
date: 2026-12-02
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/GlobalHotkeys.tsx"
  - "apps/web/src/features/command/Launcher.chord.test.tsx"
  - "apps/web/src/features/command/Launcher.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: backfilled
---

# fix(desktop): run C-then-X create chords in search mode

[#13060](https://github.com/macro-inc/macro/pull/13060), merged 2026-12-02.

## Symptom

_not recorded_

## Root cause

Fixes Desktop Factory issue df-8: Create-menu chord shortcuts (C then E, C then T, ...) type into the create menu search instead of creating the item

## Fix

The create menu's per-item shortcuts only ran with search mode off, and search mode is on by default, so the key after `c` went into the search box. The `c` shortcut now marks a chord as pending until the next key, which lets that one key run its item in either mode; later keys and menus opened another way still type into search.

## How it was found

_not recorded_

## Prevention

- **Run after the fix (passes):** `/home/eric/state/factories/desktop-factory/log/fixes/df-8/evidence/after-chord-test.txt`: all 5 chord tests pass (C then E creates in search mode; a later key, a menu not opened with `c`, and an auto-repeated key still type into search; the chord works again after a menu closed without a key).
- **Checks:** `just check`, `bun run type-check`, vitest over `src/features/command/`, `src/lib/core/hotkey/` and `src/components/app/` (108 files, 922 tests).

## Prior art

_not recorded_
