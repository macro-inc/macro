---
pr: 12181
title: "fix(mobile): fit channel chrome to side safe areas and floating chrome"
date: 2026-12-02
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileEdgeFade.test.tsx"
  - "apps/web/src/components/app/mobile/MobileEdgeFade.tsx"
  - "apps/web/src/components/app/mobile/browser-test/side-safe-area.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/browser-test/side-safe-area.html"
  - "apps/web/src/components/app/mobile/browser-test/side-safe-area.tsx"
  - "apps/web/src/features/channel/Channel/ScrollToBottomOverlay.tsx"
  - "apps/web/src/features/channel/Channel/ThreadList.tsx"
  - "apps/web/src/features/channels-view/channels-view.test.tsx"
  - "apps/web/src/features/crm/views/crm-workspace.test.tsx"
  - "apps/web/src/lib/core/component/CustomScrollbar.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): fit channel chrome to side safe areas and floating chrome

[#12181](https://github.com/macro-inc/macro/pull/12181), merged 2026-12-02.

## Symptom

A foldable phone's side safe area showed a band next to the channel fade and pushed the jump button inward too far. Channel scrollbars could also extend behind floating controls.

## Root cause

The pane clipped the fade, the jump button added an inset the app frame already reserved, and the scrollbar used the full scroller height.

## Fix

`MobileEdgeFade.tsx` extends its paint when the pane borders a side safe area. `ScrollToBottomOverlay.tsx` uses only the chrome gutter, and the scrollbar is inset between the header and composer.

## How it was found

_not recorded_

## Prevention

`MobileEdgeFade.test.tsx` and `components/app/mobile/browser-test/side-safe-area.browser.e2e.ts` cover the fade, button placement, and scrollbar.

## Prior art

None found.
