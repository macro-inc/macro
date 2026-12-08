---
pr: 7933
title: "fix(view-shell): start secondary splits without navigation"
date: 2026-10-12
area: "view-shell"
crates:
  - "web"
paths:
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
severity: user-facing
source: enriched
---

# fix(view-shell): start secondary splits without navigation

[#7933](https://github.com/macro-inc/macro/pull/7933), merged 2026-10-12.

## Symptom

A secondary split could open with the primary split's saved sidebar setting and change that preference.

## Root cause

`ViewShell.Root` bound each split to the persisted navigation preference without checking split position.

## Fix

`ViewShell.tsx` uses `handle.isFirst()` to apply the preference only to the primary split. Secondary splits start collapsed with local state.

## How it was found

_not recorded_

## Prevention

`apps/web/src/components/view-shell/ViewShell.test.tsx` checks that secondary splits open collapsed and leave the preference unchanged.

## Prior art

None found.
