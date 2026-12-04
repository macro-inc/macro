---
pr: 11174
title: "fix(calendar): stop naming Google in the connect more calendars card"
date: 2026-11-18
area: "calendar"
crates:
  - "web"
paths:
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.test.tsx"
  - "apps/web/src/features/calendar-view/components/ConnectCalendarsPromotion.tsx"
  - "apps/web/src/features/sidebar-promotion/browser-test/promotions.browser.e2e.ts"
  - "apps/web/src/features/sidebar-promotion/browser-test/promotions.tsx"
  - "apps/web/src/features/sidebar-promotion/core/promotions.ts"
  - "docs/agent-guide/setup-cards.md"
severity: user-facing
source: enriched
---

# fix(calendar): stop naming Google in the connect more calendars card

[#11174](https://github.com/macro-inc/macro/pull/11174), merged 2026-11-18.

## Symptom

The Calendar sidebar invited Outlook-only users to add another Google account.

## Root cause

The promotion copy assumed Google although its button already opened a provider chooser.

## Fix

Use provider-neutral text in `sidebar-promotion/core/promotions.ts`. Let `ConnectCalendarsPromotion.tsx` reflect available providers while preserving the dismissal identity.

## How it was found

_not recorded_

## Prevention

Updated `ConnectCalendarsPromotion.test.tsx`.

## Prior art

None found.
