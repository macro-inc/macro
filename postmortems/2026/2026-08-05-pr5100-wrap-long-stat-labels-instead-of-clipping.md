---
pr: 5100
title: "fix(dynamic-ui): wrap long stat labels instead of clipping"
date: 2026-08-05
area: "dynamic-ui"
crates:
  - "web"
paths:
  - "apps/web/src/features/dynamic-ui/core/Layout.tsx"
  - "apps/web/src/features/dynamic-ui/widgets/Stat.tsx"
severity: user-facing
source: enriched
---

# fix(dynamic-ui): wrap long stat labels instead of clipping

[#5100](https://github.com/macro-inc/macro/pull/5100), merged 2026-08-05.

## Symptom

Long uppercase Stat labels clipped in narrow rows. Even wrapping rows could keep shrinking items on one line.

## Root cause

`Stat.tsx` lacked word-break styling, and `Row` used zero minimum widths and a zero flex basis for all children.

## Fix

Allow long Stat labels to break across lines. Give wrapping rows a minimum child width and flex basis so their children can wrap.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
