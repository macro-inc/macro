---
pr: 2499
title: "fix(ui): tabs indicator jumping from start on mount"
date: 2026-04-10
area: "ui"
crates: []
paths:
  - "js/app/packages/core/component/Tabs.tsx"
severity: user-facing
source: enriched
---

# fix(ui): tabs indicator jumping from start on mount

[#2499](https://github.com/macro-inc/macro/pull/2499), merged 2026-04-10.

## Symptom

The tab indicator could animate from the start of the tab strip on mount.

## Root cause

In `Tabs.tsx`, the indicator started at zero position and width and was moved after the selected tab was measured.

## Fix

`Tabs.tsx` uses a custom `Indicator` tied to the selected tab in the segmented-control context. It measures the active tab and observes size changes to keep the indicator aligned.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
