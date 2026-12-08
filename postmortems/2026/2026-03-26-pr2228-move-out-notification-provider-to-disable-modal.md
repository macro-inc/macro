---
pr: 2228
title: "fix(platform): move out notification provider, to disable modal when not authed"
date: 2026-03-26
area: "platform"
crates: []
paths:
  - "js/app/packages/app/component/Root.tsx"
  - "js/app/packages/notifications/components/BrowserNotificationModal.tsx"
  - "js/app/packages/notifications/components/PlatformNotificationProvider.tsx"
  - "js/app/packages/tauri/src/TauriProvider.tsx"
severity: user-facing
source: enriched
---

# fix(platform): move out notification provider, to disable modal when not authed

[#2228](https://github.com/macro-inc/macro/pull/2228), merged 2026-03-26.

## Symptom

The browser notification permission prompt could show before the user signed in.

## Root cause

`BrowserNotificationModal` checked whether it should prompt without checking authentication. Its notification provider was mounted in `MaybeTauriProvider`.

## Fix

Mount `PlatformNotificationProvider` inside the app's user context in `Root.tsx` and render the modal from that provider. Require `isAuthenticated()` in the prompt condition.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
