---
pr: 13249
title: "fix(scheduling): retry booking page loads; no notification card there"
date: 2026-12-03
area: "scheduling"
crates:
  - "docs"
  - "web"
paths:
  - "apps/docs/product/booking-links.mdx"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/Layout.tsx"
  - "apps/web/src/features/notifications/components/BrowserNotificationModal.tsx"
  - "apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts"
  - "apps/web/src/features/scheduling/browser-test/fixture.tsx"
  - "apps/web/src/features/scheduling/components/booking-page-fallback.tsx"
  - "apps/web/src/features/scheduling/core/booking-error.ts"
  - "apps/web/src/features/scheduling/public-booking.test.tsx"
  - "apps/web/src/features/scheduling/public-booking.tsx"
  - "apps/web/src/features/scheduling/queries/public.test.ts"
  - "apps/web/src/features/scheduling/queries/public.ts"
  - "apps/web/src/features/scheduling/views/booking-receipt-view.tsx"
  - "apps/web/src/routes/Root.tsx"
  - "docs/agent-guide/calendar.md"
  - "docs/agent-guide/settings.md"
severity: user-facing
source: enriched
---

# fix(scheduling): retry booking page loads; no notification card there

[#13249](https://github.com/macro-inc/macro/pull/13249), merged 2026-12-03.

## Symptom

A transient load failure could leave a valid public booking page unavailable until reload. The notification permission card could also cover its time slots on a phone.

## Root cause

The public booking profile query disabled retry and offered no manual retry. The permission card mounted at the app root and reached routes without app chrome.

## Fix

The booking query retries transient errors, and the page offers Try again for a recoverable failure. `Layout.tsx` mounts the notification prompt within the app layout.

## How it was found

A development reproduction hit an unavailable page on one of twenty signed-out opens of a valid link.

## Prevention

`apps/web/src/features/scheduling/public-booking.test.tsx` and `browser-test/booking.browser.e2e.ts` cover failure and retry.

## Prior art

None found.
