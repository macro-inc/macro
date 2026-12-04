---
pr: 6616
title: "fix(channel): keep focused mobile input at collapsed pill height"
date: 2026-09-18
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/Layout.module.css"
severity: user-facing
source: backfilled
---

# fix(channel): keep focused mobile input at collapsed pill height

[#6616](https://github.com/macro-inc/macro/pull/6616), merged 2026-09-18.

## Symptom

On mobile, tapping the collapsed channel input (a 50px pill) swapped in the real composer at ~60px. The single-row compact layout on touch still used the desktop compact padding (7.5px around the row plus vertical editor padding) on top of the empty paragraph's 36px line box, which pushed the row to 60px.

## Root cause

_not recorded_

## Fix

`Layout.module.css` now gives the compact (single-row) layout a touch-specific block that mirrors the `CollapsedInput` pill it replaces: `h-12.5`, `px-2`, `gap-1.5`, a centered row, and zero vertical editor padding. The single line is shorter than the row, so the row centers it instead of padding around it.

Multi-line and reply/attachment layouts (`data-composer-compact="false"`) are untouched.

Measured in mobile Chromium (390px, coarse pointer) before/after: collapsed pill 50px; expanded row 60.38px → 50px; caret line and placeholder sit at the same x/y as the collapsed preview text.

Task: cEbtKn8f1QpH9mT45oL5H

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
