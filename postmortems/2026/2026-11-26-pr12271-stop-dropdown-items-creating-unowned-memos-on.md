---
pr: 12271
title: "fix(desktop): stop dropdown items creating unowned memos on select"
date: 2026-11-26
area: "desktop"
crates:
  - "web"
paths:
  - "apps/web/src/components/ui/components/Dropdown.test.tsx"
  - "apps/web/src/components/ui/components/Dropdown.tsx"
severity: user-facing
source: enriched
---

# fix(desktop): stop dropdown items creating unowned memos on select

[#12271](https://github.com/macro-inc/macro/pull/12271), merged 2026-11-26.

## Symptom

Selecting a dropdown item could log Solid's warning about computations created outside a root.

## Root cause

`Dropdown.Item` and `Dropdown.CheckboxItem` passed a conditional JSX prop that constructed a memo when Kobalte read `closeOnSelect` from its event handler.

## Fix

`Dropdown.tsx` computes `closeOnSelect` through a plain accessor. It preserves Shift-to-keep-open without creating an unowned memo.

## How it was found

The reported warning was reproduced by the new dropdown tests.

## Prevention

`Dropdown.test.tsx` covers selection of item and checkbox item variants.

## Prior art

None found.
