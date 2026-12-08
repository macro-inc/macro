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
source: enriched
---

# fix(desktop): run C-then-X create chords in search mode

[#13060](https://github.com/macro-inc/macro/pull/13060), merged 2026-12-02.

## Symptom

A C-then-item create shortcut could leave the launcher open with the second key in its search field.

## Root cause

Per-item bindings only ran outside search mode, which was enabled by default.

## Fix

Start a pending chord only from the actual C key shortcut and let the next eligible key invoke its create action in either mode. Clear that state so later typing and menus opened another way preserve normal search.

## How it was found

A failing launcher regression reproduced C then E leaving the menu open without creating an email.

## Prevention

Add chord handling and reset cases in `apps/web/src/features/command/Launcher.chord.test.tsx`.

## Prior art

None found.
