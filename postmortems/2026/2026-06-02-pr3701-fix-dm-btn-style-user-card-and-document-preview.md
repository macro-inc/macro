---
pr: 3701
title: "fix(user-card): fix dm btn, style user card and document preview popovers"
date: 2026-06-02
area: "user-card"
crates: []
paths:
  - "js/app/packages/core/component/DocumentPreview.tsx"
  - "js/app/packages/core/component/UserTooltip.tsx"
severity: user-facing
source: enriched
---

# fix(user-card): fix dm btn, style user card and document preview popovers

[#3701](https://github.com/macro-inc/macro/pull/3701), merged 2026-06-02.

## Symptom

The user card DM interaction closed the card before the channel lookup finished. Document popups also lacked the updated corner and shadow styling.

## Root cause

`openDM` in `UserTooltip.tsx` called `onClose` before starting the callback-based mutation.

## Fix

Await `mutateAsync`, open the returned channel, and run card close handling after the attempt. Update the DM control styling and add rounded corners and a shadow to `PopupPreview` in `DocumentPreview.tsx`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
