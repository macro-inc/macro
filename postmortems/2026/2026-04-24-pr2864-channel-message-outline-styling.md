---
pr: 2864
title: "fix[channel]: message outline styling"
date: 2026-04-24
area: "unknown"
crates: []
paths:
  - "js/app/packages/app/index.css"
  - "js/bun.lock"
severity: user-facing
source: enriched
---

# fix[channel]: message outline styling

[#2864](https://github.com/macro-inc/macro/pull/2864), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

The highlighted channel-message style in `app/index.css` positioned its outline outside the element.

## Fix

The stylesheet switches the outline offset to an inward offset. This keeps the highlight outline inside the message bounds.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
