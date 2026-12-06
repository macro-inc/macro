---
pr: 1150
title: "fix: focus loss due to settings panel"
date: 2026-01-23
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/settings/SettingsWrapper.tsx"
severity: user-facing
source: enriched
---

# fix: focus loss due to settings panel

[#1150](https://github.com/macro-inc/macro/pull/1150), merged 2026-01-23.

## Symptom

Opening the settings panel could cause focus loss.

## Root cause

_not recorded_

## Fix

`SettingsWrapper.tsx` wraps `SettingsPanel` in a local `Suspense` boundary. The panel can suspend within that boundary.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
