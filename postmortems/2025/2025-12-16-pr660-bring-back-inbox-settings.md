---
pr: 660
title: "fix: bring back inbox settings"
date: 2025-12-16
area: "repo"
crates: []
paths:
  - "js/app/packages/app/component/settings/Inbox.tsx"
  - "js/app/packages/app/component/settings/Settings.tsx"
  - "js/app/packages/core/component/TabContent.tsx"
severity: user-facing
source: enriched
---

# fix: bring back inbox settings

[#660](https://github.com/macro-inc/macro/pull/660), merged 2025-12-16.

## Symptom

The Inbox settings tab was absent in developer mode.

## Root cause

`SettingsPanel` in `Settings.tsx` omitted Inbox from the tab list, selection handler, and content.

## Fix

`Settings.tsx` registers and renders Inbox in developer mode and accepts it as a tab selection. `Inbox.tsx` renders its own padded content inside that tab.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
