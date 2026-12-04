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
source: backfilled
---

# fix: give mobile Log out and Danger zone proper settings panels

[#4899](https://github.com/macro-inc/macro/pull/4899), merged 2026-07-16.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Fixes the janky styling of the mobile-only Log out and Delete account affordances on the Account settings page (MACRO-2447).

- **Log out** (mobile): was a lone centered button in a bare `SettingsSection`. It now lives in its own `SettingsSection` → `SettingsCard`, holding just the left-aligned Log out button with standard row padding.
- **Danger zone** (native mobile): was a bare danger button under the section title. It now gets its own section with a card containing a "Delete account" row — label + description on the left, trailing danger button on the right — matching the rest of the settings design system.
- The two delete-confirmation dialogs are portaled, so they moved out of the card to sit beside the section; behavior is unchanged.

No logic changes — same `isMobile()` / `isNativeMobilePlatform()` gating, same handlers.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
