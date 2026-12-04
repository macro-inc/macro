---
pr: 6616
title: "fix(channel): keep focused mobile input at collapsed pill height"
date: 2026-09-18
area: "channel"
crates:
  - "web"
paths:
  - "apps/web/src/features/channel/Input/Layout.module.css"
severity: user-facing
source: enriched
---

# fix(channel): keep focused mobile input at collapsed pill height

[#6616](https://github.com/macro-inc/macro/pull/6616), merged 2026-09-18.

## Symptom

Tapping the 50 px collapsed channel input on mobile grew it to about 60 px.

## Root cause

The compact touch composer inherited desktop row and editor padding on top of the paragraph line box.

## Fix

Add a touch-specific compact rule in `features/channel/Input/Layout.module.css` that matches the collapsed pill's height, gutters, and gap. Center the row and remove vertical editor padding.

## How it was found

The PR records measurements of the collapsed and focused rows in mobile Chromium.

## Prevention

No new regression test added.

## Prior art

None found.
