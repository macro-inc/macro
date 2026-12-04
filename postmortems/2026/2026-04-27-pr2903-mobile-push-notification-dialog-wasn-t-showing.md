---
pr: 2903
title: "fix[mobile]: push notification dialog wasn't showing"
date: 2026-04-27
area: "unknown"
crates: []
paths:
  - "js/app/packages/core/mobile/IosPushNotificationModal.tsx"
severity: user-facing
source: enriched
---

# fix[mobile]: push notification dialog wasn't showing

[#2903](https://github.com/macro-inc/macro/pull/2903), merged 2026-04-27.

## Symptom

The iOS push notification prompt did not show.

## Root cause

In `core/mobile/IosPushNotificationModal.tsx`, the dialog was mounted continuously and received `shouldShow()` through its open prop.

## Fix

Mount the dialog inside a `Show` gated by `shouldShow()` and initialize it open. Continue dismissing the prompt through the settings callback when the dialog closes.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
