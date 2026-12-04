---
pr: 1714
title: "fix: button hover styling"
date: 2026-02-27
area: "repo"
crates: []
paths:
  - "js/app/packages/ui/components/Button.tsx"
severity: user-facing
source: enriched
---

# fix: button hover styling

[#1714](https://github.com/macro-inc/macro/pull/1714), merged 2026-02-27.

## Symptom

Custom hover classes could fail to override the shared button's default hover styles.

## Root cause

`Button.tsx` used `enabled:hover` for defaults, which the class merge did not treat as conflicting with ordinary `hover` classes.

## Fix

`Button` uses ordinary `hover` classes so caller overrides merge with the defaults. The default variant sets `disabled:hover:bg-inherit` to handle its disabled state.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#996](https://github.com/macro-inc/macro/pull/996): Addressed class composition in the shared UI components.
