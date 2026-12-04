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
source: backfilled
---

# fix(scheduling): retry booking page loads; no notification card there

[#13249](https://github.com/macro-inc/macro/pull/13249), merged 2026-12-03.

## Symptom

_not recorded_

## Root cause

A public booking page read its booking profile once, with `retry: false`, and had no way to read it again. A single dropped connection or server fault left the guest on "This booking page is unavailable." until they reloaded, although the link was fine. It turned up on dev as 1 of 20 signed-out opens of a working link.

Separately, a signed-in visitor on a phone-width booking page got the **Enable notifications** card over the lower rows of the booking calendar, hiding times they could pick. The card was mounted at the app's root, so it reached every page, including pages without the app's chrome.

## Fix

The profile read now follows the booking receipt's read policy, which already handled this:

| Failure | Retried by itself | Then shows |
| --- | --- | --- |
| Network error, 5xx, gateway timeout | up to 3 times (1, 2, 4 s) | "We could not load this booking page." with **Try again** |
| 404, 400, 401, 403, 410 (the link itself is refused) | no | "This booking page is unavailable." at once |
| Anything else (429, unreadable answer) | no | **Try again** |

The notification card moves into `AppChrome` beside the other app prompts (calendar permission, Gmail and GitHub reconnect), which never reached booking pages. Its trigger now dismisses the card when it unmounts, so navigating from the app to a page without its chrome takes the card away, and it comes back on returning.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/scheduling/browser-test/booking.browser.e2e.ts`
- `apps/web/src/features/scheduling/browser-test/fixture.tsx`
- `apps/web/src/features/scheduling/public-booking.test.tsx`
- `apps/web/src/features/scheduling/queries/public.test.ts`

## Prior art

_not recorded_
