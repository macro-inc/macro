---
pr: 11337
title: "fix(mobile): draw the top edge fade on every touch platform"
date: 2026-11-19
area: "mobile"
crates:
  - "web"
paths:
  - "apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx"
  - "apps/web/src/components/app/mobile/MobileEdgeFade.tsx"
  - "apps/web/src/components/view-shell/ViewShell.test.tsx"
  - "apps/web/src/components/view-shell/browser-test/touch-sidebar.browser.e2e.ts"
severity: user-facing
source: backfilled
---

# fix(mobile): draw the top edge fade on every touch platform

[#11337](https://github.com/macro-inc/macro/pull/11337), merged 2026-11-19.

## Symptom

_not recorded_

## Root cause

On a phone, a channel or DM scrolls its messages under the floating header pill. Outside the native iOS app nothing fades them out, so the pill sits on top of the visible author line and text of whatever message is under it.

The cause is in the shared `MobileTopEdgeFade`, not in the channel layout. The scroll top inset is correct: at the top of a conversation the first message clears the pill. The top fade, though, only rendered when `isPlatform('ios')`, a gate left from when only the iOS app floated its chrome. Floating header islands now render on every touch device, and `ChannelDetailLayout` already asks for the fade on any touch device through `TouchTopBarFade`, so the iOS check silently dropped it on Android and mobile web.

## Fix

- `MobileTopEdgeFade` (`components/app/mobile/MobileEdgeFade.tsx`) drops its iOS check. Every caller is already touch-only and sits where a floating bar or safe area sets `--mobile-content-inset-top`, and the fade still draws nothing when that inset is 0. **Every touch view on Android and mobile web now gets the top fade** (channels and DMs, Home, lists using `MobileListLayout`, split panels, Settings, Notifications), not only channels. `MobileBottomEdgeFade` never had the gate.
- `MobileEdgeFade.test.tsx` checks that the fade renders outside the iOS app. It failed before this change.
- `touch-sidebar.browser.e2e.ts` no longer rewrites the platform check to force the iOS path before it can see the fade.
- `ViewShell.test.tsx`'s `@ui` mock gets a pass-through `Layer`. Its wide touch cases now render the fade, which the mock could not.
- Desktop is unchanged: no desktop surface renders this fade.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx`
- `apps/web/src/components/view-shell/ViewShell.test.tsx`
- `apps/web/src/components/view-shell/browser-test/touch-sidebar.browser.e2e.ts`

## Prior art

_not recorded_
