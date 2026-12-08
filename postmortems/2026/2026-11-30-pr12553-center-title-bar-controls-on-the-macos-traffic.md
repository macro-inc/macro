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
source: enriched
---

# fix(desktop): center title bar controls on the macOS traffic lights

[#12553](https://github.com/macro-inc/macro/pull/12553), merged 2026-11-30.

## Symptom

The macOS title bar's app controls sat two pixels above the native window buttons.

## Root cause

`DesktopTitleBar.tsx` centered controls in a 40-pixel bar, while the native traffic lights were centered 22 pixels from the top.

## Fix

Add four pixels of top padding to the title bar. The back and forward controls, tabs, New Tab, and split buttons then share the native buttons' center line.

## How it was found

A screenshot measurement found centers at 20 and 22 pixels.

## Prevention

`view-shell/browser-test/title-bar.browser.e2e.ts` measures each control against the 22-pixel center.

## Prior art

None found.
