---
pr: 11363
title: "fix(drive): stop showing raw render errors in drive details"
date: 2026-11-18
area: "drive"
crates:
  - "web"
paths:
  - "apps/web/src/features/drive-view/components/DriveDetailView.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.test.tsx"
  - "apps/web/src/features/drive-view/views/MarkdownDetail.tsx"
severity: user-facing
source: enriched
---

# fix(drive): stop showing raw render errors in drive details

[#11363](https://github.com/macro-inc/macro/pull/11363), merged 2026-11-18.

## Symptom

Drive details could show a raw rendering exception, including the failed viewer module URL, when a PDF viewer could not load.

## Root cause

The detail error state rendered the exception's class and message directly.

## Fix

`DriveDetailView.tsx` uses `DetailErrorBoundary`, which logs the exception and shows a generic message with Try again. `MarkdownDetail.tsx` also uses user-facing error copy.

## How it was found

_not recorded_

## Prevention

`MarkdownDetail.test.tsx` covers render failures, telemetry, and retry.

## Prior art

- [#11327](https://github.com/macro-inc/macro/pull/11327): Fixed raw error display in file previews.
