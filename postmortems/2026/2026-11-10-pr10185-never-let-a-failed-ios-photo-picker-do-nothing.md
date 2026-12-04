---
pr: 10185
title: "fix(channels): never let a failed iOS photo picker do nothing"
date: 2026-11-10
area: "channels"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/features/channel/Input/InputActions.tsx"
  - "apps/web/src/features/channel/Input/browser-test/README.md"
  - "apps/web/src/features/channel/Input/browser-test/attach.browser.e2e.ts"
  - "apps/web/src/features/channel/Input/browser-test/draft.tsx"
  - "apps/web/src/features/channel/Input/create-collapsed-input-state.ts"
  - "apps/web/src/features/settings/Account.tsx"
  - "apps/web/src/lib/core/comments/discussion/DiscussionInput.test.tsx"
  - "apps/web/src/lib/core/component/Toast/Toast.tsx"
  - "apps/web/src/lib/core/mobile/nativePhotoLibrary.test.ts"
  - "apps/web/src/lib/core/mobile/nativePhotoLibrary.ts"
  - "apps/web/src/lib/i18n/locales/en/common.ts"
severity: user-facing
source: backfilled
---

# fix(channels): never let a failed iOS photo picker do nothing

[#10185](https://github.com/macro-inc/macro/pull/10185), merged 2026-11-10.

## Symptom

_not recorded_

## Root cause

Attaching photos from the composer on mobile can do nothing at all: no picker, no error.

In the iOS app, Attach files first asks the native photo library over IPC. When that call fails, the composer falls back to `fileInput.click()`. That click runs after the IPC round trip, and by then the tap's user activation is gone. WKWebView silently ignores a file-input click without user activation, so the fallback does nothing. The native error was only `console.warn`ed, so it never reached telemetry, and we can't see why the picker refused.

## Fix

```
tap Attach ─► not the iOS app ─► file input opens inside the tap (unchanged path, now synchronous)
          └─► iOS app ─► native photo library ─► picks ─► attach
                                               └─► fails ─► Telemetry.error(native reason)
                                                           └─► toast "Couldn't open your photo library"
                                                                 [Choose files] ─► file input (fresh tap)
```

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/channel/Input/browser-test/README.md`
- `apps/web/src/features/channel/Input/browser-test/attach.browser.e2e.ts`
- `apps/web/src/features/channel/Input/browser-test/draft.tsx`
- `apps/web/src/lib/core/comments/discussion/DiscussionInput.test.tsx`
- `apps/web/src/lib/core/mobile/nativePhotoLibrary.test.ts`

## Prior art

_not recorded_
