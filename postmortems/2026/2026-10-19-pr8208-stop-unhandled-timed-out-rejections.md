---
pr: 8208
title: "fix(pdf): stop unhandled \"timed out\" rejections"
date: 2026-10-19
area: "pdf"
crates:
  - "web"
paths:
  - "apps/web/src/features/block-pdf/signal/location.test.ts"
  - "apps/web/src/features/block-pdf/signal/location.ts"
  - "apps/web/src/lib/core/util/waitForSignal.test.ts"
  - "apps/web/src/lib/core/util/waitForSignal.ts"
severity: user-facing
source: enriched
---

# fix(pdf): stop unhandled "timed out" rejections

[#8208](https://github.com/macro-inc/macro/pull/8208), merged 2026-10-19.

## Symptom

Opening a PDF without a saved location, or waiting on a slow viewer or search controller, could log an unhandled `Error: timed out`.

## Root cause

`waitForSignal` rejected on timeout, while some PDF location and readiness paths did not handle the rejection.

## Fix

`waitForSignal.ts` resolves with a typed timeout result and disposes its reactive wait. `block-pdf/signal/location.ts` handles the result at its call sites and leaves the viewer at its current location when restore times out.

## How it was found

Production error monitoring showed the rejection and identified the PDF viewer call sites.

## Prevention

`apps/web/src/lib/core/util/waitForSignal.test.ts` covers the helper's timeout behavior. `apps/web/src/features/block-pdf/signal/location.test.ts` covers the PDF caller.

## Prior art

None found.
