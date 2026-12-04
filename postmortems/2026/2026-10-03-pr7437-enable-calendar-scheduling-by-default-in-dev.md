---
pr: 7437
title: "fix: enable calendar scheduling by default in dev"
date: 2026-10-03
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/lib/core/constant/featureFlags.ts"
  - "docs/AGENT_GUIDE/surfaces.md"
  - "docs/CALENDAR_SCHEDULING_V1.md"
severity: user-facing
source: backfilled
---

# fix: enable calendar scheduling by default in dev

[#7437](https://github.com/macro-inc/macro/pull/7437), merged 2026-10-03.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Calendar scheduling was hidden in development unless explicitly enabled. Use the same `onInDev` default as the other calendar flags so Settings → Calendar, booking shortcuts, and public booking pages are available in local and hosted dev.

Production still uses the PostHog flag `enable-calendar-scheduling` and remains off when the flag is absent or disabled. The existing `VITE_ENABLE_CALENDAR_SCHEDULING` override still takes precedence. Update the app guide and rollout notes to match.

Validation: `just check` and all 9 existing PostHog/settings tests pass. Chrome confirms the development booking route loads without an override (mocked scheduling response), and an isolated production-mode check confirms an absent flag is off and PostHog can enable and disable it. Five-part review passes.

Follow-up to #6608.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
