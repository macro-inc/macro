---
pr: 12013
title: "fix(calendar): keep the controls in view while Search is open on its own row"
date: 2026-11-24
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/Header.tsx"
  - "apps/web/tests/native/README.md"
  - "apps/web/tests/native/driver.ts"
  - "apps/web/tests/native/runner.ts"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(calendar): keep the controls in view while Search is open on its own row

[#12013](https://github.com/macro-inc/macro/pull/12013), merged 2026-11-24.

## Symptom

Opening Calendar Search after it wrapped onto its own row hid the period controls above it.

## Root cause

The header's visibility condition checked narrow width and expanded search without checking whether search shared the controls' row.

## Fix

Measure the container and period controls in `calendar-view/components/Header.tsx` to detect wrapping. Hide the controls only when expanded search actually overlays them.

## How it was found

Review of the earlier wrap fix found a blank band above the open search field.

## Prevention

`apps/web/tests/native/runner.ts` opens Search at 360 and 320 pixels and checks that controls stay visible.

## Prior art

- [#12011](https://github.com/macro-inc/macro/pull/12011): Moved Calendar Search to its wrapped row.
