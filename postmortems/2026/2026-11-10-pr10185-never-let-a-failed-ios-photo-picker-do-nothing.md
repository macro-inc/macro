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
source: enriched
---

# fix(channels): never let a failed iOS photo picker do nothing

[#10185](https://github.com/macro-inc/macro/pull/10185), merged 2026-11-10.

## Symptom

The iOS composer could do nothing on Attach files when the native photo picker failed.

## Root cause

The fallback clicked a file input after awaiting native IPC, when WebKit no longer had the tap's user activation.

## Fix

Centralize photo selection in `pickPhotoLibraryMediaOrFiles`. Log the native failure and offer a Choose files action whose fresh tap can open the picker. Open the browser file input directly within the initial tap on the browser path.

## How it was found

_not recorded_

## Prevention

`apps/web/src/features/channel/Input/browser-test/attach.browser.e2e.ts` covers phone attaching and the native failure fallback.

## Prior art

None found.
