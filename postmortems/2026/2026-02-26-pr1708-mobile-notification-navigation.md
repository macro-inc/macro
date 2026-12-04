---
pr: 1708
title: "fix: mobile notification navigation"
date: 2026-02-26
area: "repo"
crates: []
paths:
  - "js/app/packages/notifications/components/NotificationRoute.tsx"
  - "js/app/packages/tauri/src/navigation.ts"
  - "js/app/tauri/Cargo.lock"
severity: user-facing
source: enriched
---

# fix: mobile notification navigation

[#1708](https://github.com/macro-inc/macro/pull/1708), merged 2026-02-26.

## Symptom

Mobile notification navigation could disappear after opening or be lost before the router mounted.

## Root cause

At narrow widths, opening the notification replaced its bridge split in place, then `NotificationRoute.tsx` closed that same split. Tauri navigation also had no buffer for events arriving before router registration.

## Fix

`NotificationRoute.tsx` closes the split only if its content is still the notification bridge. `tauri/src/navigation.ts` buffers the early path and replays it when `registerNavigate` installs the router callback.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#911](https://github.com/macro-inc/macro/pull/911): Earlier browser and Tauri notification routing fix.
- [#994](https://github.com/macro-inc/macro/pull/994): Earlier mobile notification handling fix.
