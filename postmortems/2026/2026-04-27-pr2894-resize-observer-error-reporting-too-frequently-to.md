---
pr: 2894
title: "fix(analytics): resize observer error reporting too frequently to posthog"
date: 2026-04-27
area: "analytics"
crates: []
paths:
  - "js/app/packages/app/lib/analytics/analytics.ts"
severity: user-facing
source: enriched
---

# fix(analytics): resize observer error reporting too frequently to posthog

[#2894](https://github.com/macro-inc/macro/pull/2894), merged 2026-04-27.

## Symptom

A frequent `ResizeObserver` warning flooded analytics exception reporting.

## Root cause

The analytics setup in `analytics.ts` forwarded the recurring observer warning as an exception.

## Fix

Add a `before_send` filter in `initializePosthog`. Drop exception events whose `$exception_values` include the specific observer warning.

## How it was found

The PR body reports repeated occurrences in analytics error tracking.

## Prevention

No new regression test added.

## Prior art

None found.
