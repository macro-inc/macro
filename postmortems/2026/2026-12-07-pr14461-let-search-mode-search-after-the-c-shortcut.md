---
pr: 14461
title: "fix(create-menu): let search mode search after the C shortcut"
date: 2026-12-07
area: "create-menu"
crates:
  - "web"
paths:
  - "apps/web/src/features/command/Launcher.tsx"
  - "apps/web/src/features/command/Launcher.chord.test.tsx"
  - "docs/agent-guide/navigation.md"
severity: user-facing
source: written
---

# fix(create-menu): let search mode search after the C shortcut

[#14461](https://github.com/macro-inc/macro/pull/14461).

## Symptom

With search mode on, opening the Create menu with C and typing a query never
searched: the first letter ran that letter's create shortcut and closed the
menu (C, then `spre`, created a Snippet instead of finding Spreadsheet).

## Root cause

[#13060](https://github.com/macro-inc/macro/pull/13060) made the first key
after C finish a "C then X" chord in either mode. The chord stayed pending
until the next key with no time limit, so the first key typed into the search
box, however long after C, always ran as a shortcut.

## Fix

The chord now ends after `CREATE_CHORD_WINDOW_MS` (400 ms) as well as on the
next key. A quick C then E still creates an email; a key after a pause types
into the search box.

## How it was found

User report, reproduced in a browser fixture mounting the real hotkey root and
Create menu: C, a pause, then `spre` closed the menu.

## Prevention

`Launcher.chord.test.tsx` checks that a key pressed after the chord window
types into the search box and runs no shortcut.

## Prior art

[#13060](https://github.com/macro-inc/macro/pull/13060) added the chord whose
missing time limit this fixes.
