---
pr: 919
title: "fix(command): fix ghost hotkeys"
date: 2026-01-12
area: "command"
crates: []
paths:
  - "js/app/packages/app/component/Soup.tsx"
  - "js/app/packages/app/component/command/KonsoleItem.tsx"
  - "js/app/packages/core/component/Hotkey.tsx"
  - "js/app/packages/core/hotkey/utils.ts"
severity: user-facing
source: enriched
---

# fix(command): fix ghost hotkeys

[#919](https://github.com/macro-inc/macro/pull/919), merged 2026-01-12.

## Symptom

Command results could show empty or stale shortcut hints.

## Root cause

`CommandItemCard` in `KonsoleItem.tsx` rendered hints from the command's hotkey array without checking whether the token currently resolved to a usable shortcut.

## Fix

`utils.ts` adds `hasValidHotkey` to check the current token mapping for a nonempty shortcut. `KonsoleItem.tsx` gates rendering on that check and passes the token to `Hotkey.tsx`, which also suppresses empty hints.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
