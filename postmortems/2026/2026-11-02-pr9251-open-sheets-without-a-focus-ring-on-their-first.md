---
pr: 9251
title: "fix(mobile): open sheets without a focus ring on their first row"
date: 2026-11-02
area: "mobile"
crates:
  - "web"
paths:
  - ".agents/rules/web/mobile.md"
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/mobile/MobileDrawer.tsx"
  - "apps/web/src/components/app/mobile/browser-test/drawer-focus.browser.e2e.ts"
  - "apps/web/src/components/app/mobile/browser-test/fixture.tsx"
  - "apps/web/src/features/block-agent/component/EffortSelector.test.tsx"
  - "apps/web/src/features/email-thread/views/mobile-email-compose.test.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): open sheets without a focus ring on their first row

[#9251](https://github.com/macro-inc/macro/pull/9251), merged 2026-11-02.

## Symptom

Mobile sheets opened with a visible focus ring around their first row.

## Root cause

The drawer's focus trap focused the first tab stop while the page had no focused element after a touch activation.

## Fix

Default initial focus to `MobileDrawer` itself. Keep explicit focus targets and the first text field case.

## How it was found

_not recorded_

## Prevention

`drawer-focus.browser.e2e.ts` covers row sheets, Tab navigation, text fields, and explicit initial focus.

## Prior art

None found.
