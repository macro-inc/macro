---
pr: 1972
title: "fix(email): Mobile scheduled send"
date: 2026-03-16
area: "email"
crates: []
paths:
  - "js/app/packages/block-email/component/BaseInput.tsx"
  - "js/app/packages/block-email/component/date-selector.tsx"
  - "js/app/packages/block-email/component/email-date-selector.tsx"
severity: user-facing
source: enriched
---

# fix(email): Mobile scheduled send

[#1972](https://github.com/macro-inc/macro/pull/1972), merged 2026-03-16.

## Symptom

On mobile, the scheduled-send picker in a reply could be misplaced when the keyboard opened. Tapping a date or Clear could blur the input before the click registered.

## Root cause

`BaseInput.tsx` rendered the picker in a portal, and actions in `date-selector.tsx` allowed pointer down to blur the combobox before click.

## Fix

The reply composer disables the portal on mobile so the picker moves with the composer. Picker actions prevent default on pointer down and close the popup after selection or clearing.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
