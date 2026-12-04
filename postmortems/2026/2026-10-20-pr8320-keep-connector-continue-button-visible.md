---
pr: 8320
title: "fix(onboarding): keep connector continue button visible"
date: 2026-10-20
area: "onboarding"
crates:
  - "web"
paths:
  - "apps/web/src/features/onboarding/browser-test/screenshots/connector-grid-mobile.png"
  - "apps/web/src/features/onboarding/browser-test/screenshots/connector-grid.png"
  - "apps/web/src/features/onboarding/browser-test/tools-layout.browser.e2e.ts"
  - "apps/web/src/features/onboarding/views/tools-step.tsx"
  - "docs/agent-guide/login.md"
severity: user-facing
source: backfilled
---

# fix(onboarding): keep connector continue button visible

[#8320](https://github.com/macro-inc/macro/pull/8320), merged 2026-10-20.

## Symptom

_not recorded_

## Root cause

The onboarding connector list had its own fixed-height scroll area, pushing Continue partly offscreen on shorter windows and making the page awkward to scroll.

## Fix

- Let the connector catalog scroll with the page and keep Continue visible in a sticky footer that respects the mobile safe area.
- Cover scrolling, the last connector, search, and continuing at desktop, phone, and tablet sizes.
- Update the onboarding walkthrough and screenshots.

<details>
<summary>Desktop and phone screenshots</summary>





</details>

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `apps/web/src/features/onboarding/browser-test/screenshots/connector-grid-mobile.png`
- `apps/web/src/features/onboarding/browser-test/screenshots/connector-grid.png`
- `apps/web/src/features/onboarding/browser-test/tools-layout.browser.e2e.ts`

## Prior art

_not recorded_
