---
pr: 3932
title: "fix: group symmetric hotkeys together in shortcuts panel"
date: 2026-06-10
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/settings/Shortcuts.tsx"
severity: user-facing
source: enriched
---

# fix: group symmetric hotkeys together in shortcuts panel

[#3932](https://github.com/macro-inc/macro/pull/3932), merged 2026-06-10.

## Symptom

Related shortcuts appeared apart in the Splits and Unified List settings sections.

## Root cause

The arrays in `app/component/settings/Shortcuts.tsx` displayed paired actions in separated positions.

## Fix

The arrays place paired actions next to each other. The reordered entries include backward and forward navigation, left and right focus, and vertical selection.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
