---
pr: 4054
title: "fix(sidebar): fix overlap in collapsed calls widget"
date: 2026-06-12
area: "sidebar"
crates: []
paths:
  - "js/app/packages/channel/Call/InCallPanel/InCallPanelView.tsx"
severity: user-facing
source: enriched
---

# fix(sidebar): fix overlap in collapsed calls widget

[#4054](https://github.com/macro-inc/macro/pull/4054), merged 2026-06-12.

## Symptom

Controls could overlap in the collapsed call widget.

## Root cause

`InCallPanel` rendered the full-call expand control even when `slim()` was true.

## Fix

`InCallPanelView.tsx` hides that control in collapsed mode and removes its slim-mode pulse styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
