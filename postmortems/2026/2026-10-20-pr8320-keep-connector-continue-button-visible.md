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
source: enriched
---

# fix(onboarding): keep connector continue button visible

[#8320](https://github.com/macro-inc/macro/pull/8320), merged 2026-10-20.

## Symptom

On shorter screens, the onboarding connector catalog pushed Continue partially offscreen and scrolled separately from the page.

## Root cause

`ToolsStep` gave the catalog a fixed-height scroll region and placed Continue after it.

## Fix

Let the catalog scroll with the page in `tools-step.tsx`. Keep Continue in a sticky footer with mobile safe-area padding.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
