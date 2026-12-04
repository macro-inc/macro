---
pr: 8009
title: "fix(marketing): open the booking dialog for links with tracking parameters"
date: 2026-10-13
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.test.tsx"
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.tsx"
severity: user-facing
source: enriched
---

# fix(marketing): open the booking dialog for links with tracking parameters

[#8009](https://github.com/macro-inc/macro/pull/8009), merged 2026-10-13.

## Symptom

Clicking Talk to us on the deployed dev site opened a booking tab instead of the on-page dialog.

## Root cause

`DemoBookingDialog` required an exact URL match, but analytics could append a query parameter at click time.

## Fix

Compare the link origin and pathname with `DEMO_BOOKING_URL` in `DemoBookingDialog.tsx`. Tracking parameters no longer prevent the click from opening the dialog.

## How it was found

The PR body records reproducing the issue on the deployed dev site.

## Prevention

`DemoBookingDialog.test.tsx` verifies that a link with tracking parameters opens the dialog.

## Prior art

None found.
