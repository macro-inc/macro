---
pr: 2232
title: "fix: persistent tab state bug"
date: 2026-03-27
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
  - "js/app/packages/core/hotkey/hotkeys.ts"
  - "js/app/packages/core/hotkey/utils.ts"
severity: user-facing
source: enriched
---

# fix: persistent tab state bug

[#2232](https://github.com/macro-inc/macro/pull/2232), merged 2026-03-27.

## Symptom

Soup's saved tab state could restore at the wrong time, leaving the initial preview state unset for the first effect.

## Root cause

In `SoupViewList` in `js/app/packages/app/component/next-soup/soup-view/soup-view.tsx`, the component body restored multiple settings in a batch before mount.

## Fix

Restore the preview entity synchronously for the first-render effect. Move restoration of filters, sort, and active tab into `onMount`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
