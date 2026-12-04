---
pr: 9588
title: "fix(email-view): bring back the Focus importance meter's colors and score"
date: 2026-11-04
area: "email-view"
crates:
  - "web"
paths:
  - "apps/web/src/features/email-view/browser-test/focus-rows.browser.e2e.ts"
  - "apps/web/src/features/email-view/components/EmailFocusBadges.tsx"
  - "docs/agent-guide/email.md"
severity: user-facing
source: backfilled
---

# fix(email-view): bring back the Focus importance meter's colors and score

[#9588](https://github.com/macro-inc/macro/pull/9588), merged 2026-11-04.

## Symptom

_not recorded_

## Root cause

Focus's importance meter went to neutral gray bars with the score only in a tooltip. That made rows harder to compare at a glance, so this brings the original look back.

## Fix

- **`EmailFocusBadges.tsx`:** restores the band colors (green, lime, yellow, orange, red), the visible score beside the bars, and the original bar size.
- **Behaviour kept:** the meter still shows only under the importance sort. Most recent has no meter, and touch layouts have no sort menu, so they don't show it.
- **`focus-rows.browser.e2e.ts`:** now expects the visible score and a distinct color per band.
- **`docs/agent-guide/email.md`:** describes the colors and score.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/email-view/browser-test/focus-rows.browser.e2e.ts`

## Prior art

_not recorded_
