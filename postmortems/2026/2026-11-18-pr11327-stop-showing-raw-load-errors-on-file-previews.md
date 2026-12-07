---
pr: 11327
title: "fix(drive): stop showing raw load errors on file previews"
date: 2026-11-18
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/FileDetail.test.tsx"
  - "apps/web/src/features/drive-view/components/FileDetail.tsx"
severity: user-facing
source: enriched
---

# fix(drive): stop showing raw load errors on file previews

[#11327](https://github.com/macro-inc/macro/pull/11327), merged 2026-11-18.

## Symptom

A failed Drive file preview displayed raw internal error text below its user-facing message.

## Root cause

`FileDetailBodyState` rendered the load exception directly, and the content error boundary did not report render failures to telemetry.

## Fix

`FileDetail.tsx` shows a plain message and Try again action for load failures. It logs render failures through `Telemetry.error` and uses the same retry label in the render error boundary.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/drive-view/components/FileDetail.test.tsx` covers the plain load error, retry, and render error reporting.

## Prior art

None found.
