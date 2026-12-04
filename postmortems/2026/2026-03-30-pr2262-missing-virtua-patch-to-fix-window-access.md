---
pr: 2262
title: "fix: missing virtua patch to fix window access"
date: 2026-03-30
area: "repo"
crates: []
paths:
  - "js/app/bun.lock"
  - "js/app/package.json"
  - "js/app/patches/virtua%400.48.8.patch"
severity: user-facing
source: enriched
---

# fix: missing virtua patch to fix window access

[#2262](https://github.com/macro-inc/macro/pull/2262), merged 2026-03-30.

## Symptom

_not recorded_

## Root cause

The Solid version of Virtua looked up `ResizeObserver` through the observed element's document and window.

## Fix

Register a patch for Virtua in `js/app/package.json`. In the patched `lib/solid/index.jsx`, construct the observer directly with `window.ResizeObserver`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
