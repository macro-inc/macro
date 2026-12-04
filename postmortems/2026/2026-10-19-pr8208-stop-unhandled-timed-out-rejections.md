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
source: backfilled
---

# fix(pdf): stop unhandled "timed out" rejections

[#8208](https://github.com/macro-inc/macro/pull/8208), merged 2026-10-19.

## Symptom

_not recorded_

## Root cause

The top unhandled promise rejection in production is `Error: timed out` from the PDF viewer, which hits about 32 users a day (Datadog `service:web-app @error.source:unhandledrejection`). It comes from `waitForSignal`, which rejected whenever its condition was not met in time, and no caller handled the rejection:

- `useGoToPreviousLocation` waited 300 ms for a saved view location. A PDF opened for the first time has none, so every first open, and every nested preview, rejected.
- The 3 s viewer-ready and find-controller waits rejected on slow devices and large documents.

None of these timeouts means the PDF failed to load. Load failures go through the block loader's error UI. The viewer just stayed at the top of the document, or at the page it had reached, while the rejection surfaced as an error.

## Fix

```
before: waitForSignal ──timeout──▶ reject ──(nobody awaits)──▶ unhandledrejection
after:  waitForSignal ──timeout──▶ resolve(err({ kind: 'timeout' })) ──▶ caller returns early
```

`waitForSignal` now returns `Promise<Result<T, WaitForSignalTimeout>>`, following FE-36. Each caller decides what a timeout means. For location restore, a timeout means the viewer is left where it is, which is already a usable state.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/block-pdf/signal/location.test.ts`
- `apps/web/src/lib/core/util/waitForSignal.test.ts`

## Prior art

_not recorded_
