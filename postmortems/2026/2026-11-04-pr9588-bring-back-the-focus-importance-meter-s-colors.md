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
source: enriched
---

# fix(email-view): bring back the Focus importance meter's colors and score

[#9588](https://github.com/macro-inc/macro/pull/9588), merged 2026-11-04.

## Symptom

The email Focus importance meter showed gray bars and hid the score in a tooltip, making rows harder to compare.

## Root cause

The meter rendered color-neutral bars irrespective of the score band.

## Fix

Restore band colors, bar sizing, and the visible score in `EmailFocusBadges.tsx`. Continue showing the meter under importance sorting.

## How it was found

_not recorded_

## Prevention

Update `focus-rows.browser.e2e.ts` to check the score and band colors.

## Prior art

None found.
