---
pr: 890
title: "fix: loading doc takes forever race condition"
date: 2026-01-09
area: "repo"
crates: []
paths:
  - "js/app/packages/block-pdf/component/Document.tsx"
  - "js/app/packages/block-pdf/signal/location.ts"
severity: user-facing
source: enriched
---

# fix: loading doc takes forever race condition

[#890](https://github.com/macro-inc/macro/pull/890), merged 2026-01-09.

## Symptom

The PDF block could stay on its loading screen while restoring a previous location.

## Root cause

`Document.tsx` accepted a size with zero width or height. In `signal/location.ts`, restoring the previous location did not wait for the viewer to be ready with visible pages.

## Fix

`Document` waits for both dimensions to be nonzero. `useGoToPreviousLocation` uses `waitForSignal` with the shared scroll-readiness check before it restores the location hash.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
