---
pr: 4693
title: "fix(settings): focus panel on mount so Escape works immediately"
date: 2026-07-10
area: "settings"
crates: []
paths:
  - "js/app/packages/app/component/settings/Settings.tsx"
severity: user-facing
source: enriched
---

# fix(settings): focus panel on mount so Escape works immediately

[#4693](https://github.com/macro-inc/macro/pull/4693), merged 2026-07-10.

## Symptom

Pressing Escape after opening Settings did nothing until the user clicked inside the panel.

## Root cause

The settings DOM hotkey scope activated on `focusin`, but `SettingsPanel` did not focus its container on mount.

## Fix

In `js/app/packages/app/component/settings/Settings.tsx`, focus the container immediately after attaching hotkeys. This activates the scope when the panel opens.

## How it was found

A user reported that Escape only worked after clicking inside Settings.

## Prevention

No new regression test added.

## Prior art

None found.
