---
pr: 9364
title: "fix(tabs): size desktop tabs like browser tabs with even padding"
date: 2026-11-04
area: "tabs"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/tab-layout/DesktopTabStrip.tsx"
severity: user-facing
source: enriched
---

# fix(tabs): size desktop tabs like browser tabs with even padding

[#9364](https://github.com/macro-inc/macro/pull/9364), merged 2026-11-04.

## Symptom

Desktop tabs were narrow, and the close control nearly filled their height.

## Root cause

In `tab-layout/DesktopTabStrip.tsx`, tab sizing and padding limited available room, and the strip hid overflow.

## Fix

Give tabs a larger preferred width and a minimum width, with a 32 px height and even close-button inset. Enable horizontal overflow and scroll the active tab into view.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
