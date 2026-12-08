---
pr: 8157
title: "fix(settings): align account profile values and tighten log out card"
date: 2026-10-16
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Account.tsx"
severity: user-facing
source: enriched
---

# fix(settings): align account profile values and tighten log out card

[#8157](https://github.com/macro-inc/macro/pull/8157), merged 2026-10-16.

## Symptom

Account profile controls started at inconsistent horizontal positions, and the Log out card had too much padding.

## Root cause

`Account.tsx` pushed each control to the right at its own width and wrapped the logout row in an extra padded section.

## Fix

Use a shared left-aligned, responsive value column and a tooltip for the truncated email. Render the logout row in a card without the extra section padding.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
