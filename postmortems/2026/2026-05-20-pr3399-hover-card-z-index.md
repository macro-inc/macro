---
pr: 3399
title: "fix(ui): hover card z-index"
date: 2026-05-20
area: "ui"
crates: []
paths:
  - "js/app/packages/app/index.css"
  - "js/app/packages/core/component/HoverCard.tsx"
severity: user-facing
source: enriched
---

# fix(ui): hover card z-index

[#3399](https://github.com/macro-inc/macro/pull/3399), merged 2026-05-20.

## Symptom

Hover cards could render below modal content.

## Root cause

`HoverCard` did not use the tooltip stacking level.

## Fix

`index.css` defines the modal and tooltip z-index tokens. `HoverCard.tsx` applies `z-tool-tip` to the card content.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
