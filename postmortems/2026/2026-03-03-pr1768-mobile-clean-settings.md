---
pr: 1768
title: "fix[mobile]: clean settings"
date: 2026-03-03
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/component/settings/Inbox.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: clean settings

[#1768](https://github.com/macro-inc/macro/pull/1768), merged 2026-03-03.

## Symptom

Mobile Settings displayed the Shortcuts tab.

## Root cause

`SettingsPanel` added Shortcuts to the tab list unconditionally.

## Fix

Only add Shortcuts when `isMobile()` is false. Remove the developer-only Inbox tab and its `Inbox.tsx` settings component.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#660](https://github.com/macro-inc/macro/pull/660): It previously restored the Inbox settings tab removed here.
