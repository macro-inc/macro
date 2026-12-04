---
pr: 12553
title: "fix(desktop): center title bar controls on the macOS traffic lights"
date: 2026-11-30
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/AGENTS.md"
  - "apps/web/src/components/app/DesktopTitleBar.tsx"
  - "apps/web/src/components/view-shell/browser-test/title-bar.browser.e2e.ts"
  - "apps/web/src/components/view-shell/browser-test/title-bar.html"
  - "apps/web/src/components/view-shell/browser-test/title-bar.tsx"
severity: user-facing
source: backfilled
---

# fix(desktop): center title bar controls on the macOS traffic lights

[#12553](https://github.com/macro-inc/macro/pull/12553), merged 2026-11-30.

## Symptom

_not recorded_

## Root cause

https://macro.com/app/task/01a22e5b-b933-72bc-93f4-4cf54d5d81fa (MACRO-6868)

## Fix

`DesktopTitleBar` centered its controls on its 40px bar (20px down), while `trafficLightPosition` puts the macOS window buttons' centers 22px down; a 4px top pad moves back/forward, the tabs, New Tab and the split buttons onto the traffic lights' center line.

## How it was found

_not recorded_

## Prevention

- New backend-free regression `title-bar.browser.e2e.ts` (view-shell browser suite) renders the real `DesktopTitleBar` with stand-in tab and split managers and asserts every control's center is 22px down; it fails at 20px without the fix and passes with it.
- `DesktopTitleBar.test.tsx`, web type-check and `just check` pass.
- Before/after screenshots from that fixture, with stand-in traffic lights at their native position and a guide line at 22px, are below.

## Prior art

_not recorded_
