---
pr: 10139
title: "fix(tabs): keep desktop tab widths stable while a title changes"
date: 2026-11-09
area: "tabs"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/tab-layout/DesktopTabStrip.tsx"
severity: user-facing
source: backfilled
---

# fix(tabs): keep desktop tab widths stable while a title changes

[#10139](https://github.com/macro-inc/macro/pull/10139), merged 2026-11-09.

## Symptom

_not recorded_

## Root cause

The desktop tab list was sized from its tabs' title text, so each tab took the width of its title instead of its 18rem basis. Typing in a document title resized the tabs on every keystroke.

## Fix

Size the tab list from the tabs' flex basis plus gaps. Tabs sit at full width while there is room and shrink evenly when there isn't. Their width no longer depends on their titles.

MACRO-01a1c0f7-c7b1-7533-b586-fc71fc31f7da

Macro agent session: https://macro.com/app/agent/dcbdef34-6517-5867-bda8-b5f5914fecb8

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
