---
pr: 3351
title: "fix(mobile channels): lightbox zoompinch waits for image load"
date: 2026-05-18
area: "mobile channels"
crates: []
paths:
  - "js/app/packages/core/component/Zoompinch.tsx"
severity: user-facing
source: enriched
---

# fix(mobile channels): lightbox zoompinch waits for image load

[#3351](https://github.com/macro-inc/macro/pull/3351), merged 2026-05-18.

## Symptom

The lightbox could attempt its initial image centering before the image had usable dimensions.

## Root cause

`Zoompinch` applied the initial transform unconditionally on the init event.

## Fix

In `Zoompinch.tsx`, attempt centering on init and update. Apply it once, after both canvas and wrapper bounds have positive width and height.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
