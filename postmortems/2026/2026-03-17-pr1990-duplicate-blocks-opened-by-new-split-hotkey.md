---
pr: 1990
title: "fix: duplicate blocks opened by new split hotkey"
date: 2026-03-17
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
severity: user-facing
source: enriched
---

# fix: duplicate blocks opened by new split hotkey

[#1990](https://github.com/macro-inc/macro/pull/1990), merged 2026-03-17.

## Symptom

The new-split hotkey opened a duplicate of the currently active block.

## Root cause

`GlobalShortcuts` used the active split content as the new split target and enabled duplication.

## Fix

Always pass the inbox list view as the target in `GlobalHotkeys.tsx`. The shortcut still requests a new split.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
