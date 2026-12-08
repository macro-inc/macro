---
pr: 13855
title: "fix(teammate): mask secret fields in every open tab for a whole-screen capture"
date: 2026-12-04
area: "teammate"
crates:
  - "teammate"
paths:
  - "packages/teammate/behavior/capabilities/browser/DESIGN.md"
  - "packages/teammate/behavior/capabilities/browser/session.ts"
  - "packages/teammate/behavior/capabilities/browser/test/chromium.test.ts"
  - "postmortems/2026/2026-12-04-pr13855-mask-secret-fields-in-every-open-tab-for-a-whole-screen-capt.md"
severity: user-facing
source: written
---

# fix(teammate): mask secret fields in every open tab for a whole-screen capture

[#13855](https://github.com/macro-inc/macro/pull/13855), merged 2026-12-04.

## Symptom

A whole-screen screenshot (also used for approval cards) could show a card or password field from a tab other than the current one.

## Root cause

`shoot` put the mask style only on the current tab's page, though the display can show any window or tab.

## Fix

The mask style goes on every frame of every open tab before the capture and comes off after; a frame that can't be masked refuses the capture.

## How it was found

Code reading (an audit of the teammate runtime).

## Prevention

`browser/test/chromium.test.ts`: a screen capture of another tab's card field is black, and the page is unmasked after.

## Prior art

None found.
