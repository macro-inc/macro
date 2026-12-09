---
pr: 4899
title: "fix: give mobile Log out and Danger zone proper settings panels"
date: 2026-07-16
area: "repo"
crates:
  - "web"
paths:
  - "apps/web/src/features/settings/Account.tsx"
severity: user-facing
source: enriched
---

# fix: give mobile Log out and Danger zone proper settings panels

[#4899](https://github.com/macro-inc/macro/pull/4899), merged 2026-07-16.

## Symptom

The mobile Account page showed Log out and Delete account as bare buttons without normal settings row styling.

## Root cause

`Account` rendered the mobile actions outside the standard settings cards and rows.

## Fix

`Account.tsx` places Log out in a `SettingsCard` and uses a labeled row with a trailing danger button for Delete account. The confirmation dialogs sit alongside the card.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
