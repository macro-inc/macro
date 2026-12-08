---
pr: 3327
title: "fix(ui): channel button sizes"
date: 2026-05-18
area: "ui"
crates: []
paths:
  - "js/app/packages/channel/Input/ActionButton.tsx"
  - "js/app/packages/channel/Input/SendAction.tsx"
severity: user-facing
source: enriched
---

# fix(ui): channel button sizes

[#3327](https://github.com/macro-inc/macro/pull/3327), merged 2026-05-18.

## Symptom

Channel composer action and send buttons used the medium icon size.

## Root cause

Both `InputActionButton` and `SendAction` specified `icon-md`.

## Fix

Switch the two channel input controls to `icon-sm` in `ActionButton.tsx` and `SendAction.tsx`. This makes the composer controls more compact.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
