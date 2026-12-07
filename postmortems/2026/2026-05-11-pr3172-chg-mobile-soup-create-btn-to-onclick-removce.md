---
pr: 3172
title: "fix(create): chg mobile soup create btn to onClick, removce duplicate hk registraction for create"
date: 2026-05-11
area: "create"
crates: []
paths:
  - "js/app/packages/app/component/GlobalHotkeys.tsx"
  - "js/app/packages/app/component/Launcher.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-mobile-create-button.tsx"
severity: user-facing
source: enriched
---

# fix(create): chg mobile soup create btn to onClick, removce duplicate hk registraction for create

[#3172](https://github.com/macro-inc/macro/pull/3172), merged 2026-05-11.

## Symptom

The mobile Soup create button used the previous event handler, and create hotkeys were registered twice.

## Root cause

The mobile create component did not use a click handler, while `GlobalHotkeys.tsx` separately registered per-block shortcuts also handled by the launcher.

## Fix

Use `onClick` in `soup-view-mobile-create-button.tsx`. Remove duplicate per-block registration from `GlobalHotkeys.tsx` and handle the create shortcut group in `Launcher.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#317](https://github.com/macro-inc/macro/pull/317): Earlier fix to launcher create commands.
