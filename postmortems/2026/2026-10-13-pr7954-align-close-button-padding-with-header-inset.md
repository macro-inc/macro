---
pr: 7954
title: "fix(split-layout): align close button padding with header inset"
date: 2026-10-13
area: "split-layout"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/split-layout/components/SplitHeader.tsx"
  - "apps/web/src/components/view-shell/ViewShell.tsx"
severity: user-facing
source: enriched
---

# fix(split-layout): align close button padding with header inset

[#7954](https://github.com/macro-inc/macro/pull/7954), merged 2026-10-13.

## Symptom

The split header's close button had a different left inset from its top inset.

## Root cause

`SplitHeader.tsx` used a 5 px outer offset in addition to the close wrapper's 8 px padding, and `ViewShell.tsx` used 13 px in its top bar.

## Fix

The legacy header uses a 4 px offset, and the composable top bar uses 12 px directly. Both place the button 12 px from the left.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
