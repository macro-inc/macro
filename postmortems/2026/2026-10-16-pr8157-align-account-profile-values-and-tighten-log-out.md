---
pr: 8157
title: "fix(settings): align account profile values and tighten log out card"
date: 2026-10-16
area: "settings"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Account.tsx"
severity: user-facing
source: backfilled
---

# fix(settings): align account profile values and tighten log out card

[#8157](https://github.com/macro-inc/macro/pull/8157), merged 2026-10-16.

## Symptom

_not recorded_

## Root cause

Two layout problems on Settings → Account:

- In the Profile card, each control was pushed to the right edge at its own width. The upload circle, the email, and the First/Last Name inputs all started at different x positions, which looked ragged.
- The Log out card was noticeably taller than the plan card right above it.

## Fix

- `Row` in `apps/web/src/features/settings/Account.tsx` now puts its control in a shared left-aligned column, `w-80` capped at `55cqw`. Every control in the card starts at the same left edge. The cap keeps the label and the value on one line at phone width instead of wrapping.
- `NameInput` sits 13px to the left (its padding plus border) and is 13px wider. When unfocused, its text lines up flush with the email. When focused, the box grows outward.
- The email truncates instead of overflowing the column. A truncated address is still readable through the shared `Tooltip` on a focusable trigger (FE-24).
- The desktop/OTA update and version rows use the same `Row`, so they line up too. Their status text and button wrap at narrow widths, so the card's `overflow-hidden` can't clip the button. Other settings pages that use `SettingsRow` directly are unchanged.
- The Log out row now renders in a bare `SettingsCard`, the same as the plan card. The `SettingsSection` wrapper around it added a second `p-5` of padding on top of the row's own padding.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
