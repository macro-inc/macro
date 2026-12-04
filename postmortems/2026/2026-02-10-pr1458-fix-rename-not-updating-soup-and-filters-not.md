---
pr: 1458
title: "fix(soup): fix rename not updating soup and filters not restoring on navigate"
date: 2026-02-10
area: "soup"
crates: []
paths:
  - "js/app/packages/app/component/next-soup/soup-view/soup-view-context.tsx"
  - "js/app/packages/app/component/next-soup/soup-view/soup-view.tsx"
severity: user-facing
source: enriched
---

# fix(soup): fix rename not updating soup and filters not restoring on navigate

[#1458](https://github.com/macro-inc/macro/pull/1458), merged 2026-02-10.

## Symptom

Renamed entities stayed stale in Soup, and filters could disappear when returning from a block.

## Root cause

The rows memo in `soup-view-context.tsx` reconciled mapped entities with previous rows. `soup-view.tsx` skipped saving state without a virtualizer and toggled saved filters during restoration.

## Fix

Map fresh rows directly from `entities()`. Cache state even without virtualizer data, restore saved filters with `activate`, and fall back to offset zero.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#1415](https://github.com/macro-inc/macro/pull/1415): It added the scroll and view state restoration modified here.
