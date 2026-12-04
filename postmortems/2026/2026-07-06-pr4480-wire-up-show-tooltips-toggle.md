---
pr: 4480
title: "fix(settings): wire up \"Show tooltips\" toggle"
date: 2026-07-06
area: "settings"
crates: []
paths:
  - "js/app/packages/ui/components/Tooltip.tsx"
severity: user-facing
source: enriched
---

# fix(settings): wire up "Show tooltips" toggle

[#4480](https://github.com/macro-inc/macro/pull/4480), merged 2026-07-06.

## Symptom

Turning off Show tooltips in Settings had no visible effect.

## Root cause

The setting wrote `tooltipsEnabled`, but the shared `Tooltip` only consulted its own `disabled` prop.

## Fix

`js/app/packages/ui/components/Tooltip.tsx` disables a tooltip when the global setting is off or the local prop disables it. All callers of the shared control inherit the preference.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
