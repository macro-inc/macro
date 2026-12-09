---
pr: 4479
title: "fix(mobile): call controls no longer hidden under nav bar"
date: 2026-07-06
area: "mobile"
crates: []
paths:
  - "js/app/packages/channel/Call/CallOverlay.tsx"
severity: user-facing
source: enriched
---

# fix(mobile): call controls no longer hidden under nav bar

[#4479](https://github.com/macro-inc/macro/pull/4479), merged 2026-07-06.

## Symptom

On mobile web, the bottom navigation bar covered the in-call controls.

## Root cause

In `channel/Call/CallOverlay.tsx`, the full-height flex container reserved no room for the absolute-positioned mobile dock.

## Fix

Apply mobile bottom padding using `--mobile-content-inset-bottom` on the root `CallOverlay` container. This puts the controls above the dock.

## How it was found

A user reported that the call controls appeared under the mobile web navigation bar.

## Prevention

No new regression test added.

## Prior art

None found.
