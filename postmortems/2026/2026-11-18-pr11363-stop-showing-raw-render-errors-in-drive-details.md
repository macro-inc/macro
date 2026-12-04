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
source: backfilled
---

# fix(drive): stop showing raw render errors in drive details

[#11363](https://github.com/macro-inc/macro/pull/11363), merged 2026-11-18.

## Symptom

_not recorded_

## Root cause

When a Drive detail threw while rendering, the error panel printed the
error class and message to the user. A real case is a PDF whose lazily
loaded viewer code fails to download (offline, or a stale deploy):

`TypeError: Failed to fetch dynamically imported module: https://<host>/src/features/drive-view/views/PdfDetail.tsx`

This is the same leak #11327 fixes for file previews, in the panel that
documents, tasks and other Drive details share.

## Fix

- `MarkdownDetailBodyState` (`drive-view/views/MarkdownDetail.tsx`) shows
  only "This <entity> couldn’t be displayed." and its action.
- The Drive detail boundary moves out of `DriveDetailView` into
  `DetailErrorBoundary`. It records the error with `Telemetry.error`
  (`surface`, `entity.type`, `entity.id`) and offers **Try again** instead
  of "Reset". Try again re-renders the detail, and the lazy loader retries a
  failed import.
- `MarkdownDetail.test.tsx`: the panel shows no error text, and the
  boundary records the error once, shows the plain message, and recovers on
  Try again. Both tests fail against `main`'s `MarkdownDetail.tsx`:

```
   × shows a plain message for an error, never the error itself 14ms
   × records a render error on telemetry and tries again 2ms
⎯⎯⎯⎯⎯⎯⎯ Failed Tests 2 ⎯⎯⎯⎯⎯⎯⎯
AssertionError: expected 'This task couldn’t be displayed.TypeE…' not to contain 'TypeError'
```

  With the fix: `Tests 2 passed (2)`.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/drive-view/views/MarkdownDetail.test.tsx`

## Prior art

_not recorded_
