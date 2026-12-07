---
pr: 7707
title: "fix(desktop): add Applications shortcut and DMG installer layout"
date: 2026-10-07
area: "desktop"
crates: []
paths:
  - "nix/dmg-layout.py"
  - "nix/tauri-desktop.nix"
severity: user-facing
source: enriched
---

# fix(desktop): add Applications shortcut and DMG installer layout

[#7707](https://github.com/macro-inc/macro/pull/7707), merged 2026-10-07.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

The DMG packaging adds an Applications shortcut so the app can be dragged into it. `nix/dmg-layout.py` writes a compact Finder window layout into the installer volume.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
