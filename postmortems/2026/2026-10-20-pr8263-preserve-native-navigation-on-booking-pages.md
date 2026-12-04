---
pr: 8263
title: "fix(scheduling): preserve native navigation on booking pages"
date: 2026-10-20
area: "scheduling"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/routes/public-booking-shell.test.tsx"
  - "apps/web/src/routes/public-booking-shell.tsx"
  - "apps/web/src/routes/shells.tsx"
  - "docs/agent-guide/calendar.md"
severity: user-facing
source: enriched
---

# fix(scheduling): preserve native navigation on booking pages

[#8263](https://github.com/macro-inc/macro/pull/8263), merged 2026-10-20.

## Symptom

Opening a booking mention in the native app could leave the user on a page without app navigation.

## Root cause

The focused booking route did not provide a persistent navigation control independent of page loading and receipt state.

## Fix

The booking shell adds a sticky Back to Macro button outside the loading boundaries. It replaces the route through the native hash router and respects safe-area insets.

## How it was found

_not recorded_

## Prevention

`routes/public-booking-shell.test.tsx` covers route replacement, suspended content, receipts, and browser or embed visibility.

## Prior art

None found.
