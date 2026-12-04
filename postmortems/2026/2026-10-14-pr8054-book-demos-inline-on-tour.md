---
pr: 8054
title: "fix(marketing): book demos inline on /tour"
date: 2026-10-14
area: "marketing"
crates:
  - "marketing"
paths:
  - "apps/marketing/src/features/marketing/components/DemoBookingDialog.tsx"
  - "apps/marketing/src/features/marketing/components/sales/DemoBookingInline.tsx"
  - "apps/marketing/src/features/marketing/components/sales/SalesCalculator.tsx"
  - "apps/marketing/src/features/marketing/views/SalesPage.tsx"
  - "apps/marketing/src/features/marketing/views/sales-page.css"
severity: user-facing
source: enriched
---

# fix(marketing): book demos inline on /tour

[#8054](https://github.com/macro-inc/macro/pull/8054), merged 2026-10-14.

## Symptom

The tour replaced inline demo booking with a link, and its primary booking buttons opened a dialog.

## Root cause

The booking move in #7991 removed the inline embed and routed page interactions through the global booking dialog.

## Fix

The tour adds `DemoBookingInline`, a lazy frame that falls back to a booking link if embedding fails. `SalesPage.tsx` and `SalesCalculator.tsx` direct page clicks to the inline section.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#7991](https://github.com/macro-inc/macro/pull/7991): The booking migration removed the tour embed.
