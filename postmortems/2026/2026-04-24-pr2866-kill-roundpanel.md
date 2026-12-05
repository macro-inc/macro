---
pr: 2866
title: "fix(ui): kill roundpanel"
date: 2026-04-24
area: "ui"
crates: []
paths:
  - "js/app/packages/app/component/HotkeyDebugger.tsx"
  - "js/app/packages/app/component/TeamInviteAcceptance.tsx"
  - "js/app/packages/core/component/RoundPanel.tsx"
severity: user-facing
source: enriched
---

# fix(ui): kill roundpanel

[#2866](https://github.com/macro-inc/macro/pull/2866), merged 2026-04-24.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`TeamInviteAcceptance.tsx` switches its invitation card to `Panel` and the change removes `RoundPanel.tsx`. `HotkeyDebugger.tsx` also updates the table header styling.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
