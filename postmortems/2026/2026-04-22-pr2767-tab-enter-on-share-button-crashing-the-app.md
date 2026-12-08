---
pr: 2767
title: "fix(share): tab + enter on share button crashing the app"
date: 2026-04-22
area: "share"
crates: []
paths:
  - "js/app/packages/core/component/TopBar/ShareButton.tsx"
severity: user-facing
source: enriched
---

# fix(share): tab + enter on share button crashing the app

[#2767](https://github.com/macro-inc/macro/pull/2767), merged 2026-04-22.

## Symptom

Tabbing to the Share options trigger and pressing Enter could crash the app.

## Root cause

_not recorded_

## Fix

`ShareOptions` in `js/app/packages/core/component/TopBar/ShareButton.tsx` handles Enter and Space on the dropdown trigger. It stops propagation, prevents default handling, and toggles the menu's open state directly.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
